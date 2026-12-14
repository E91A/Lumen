use lumen::storage::{
    explorer::Explorer,
    files::{Kind, Reader},
    Result, SECTOR,
};

const SECTORS: usize = 4096;
const FAT: usize = 24;
const HEAP: usize = 96;
const ROOT: usize = HEAP + 2;
const LAST: usize = HEAP + 8;
type Block = [u8; SECTOR];
struct Disk(Vec<Block>);
impl Reader for Disk {
    fn sectors(&self) -> u64 {
        SECTORS as u64
    }

    fn read(&mut self, lba: u64, out: &mut [u8]) -> Result<()> {
        assert_eq!(out.len() % SECTOR, 0);
        assert!(lba < SECTORS as u64 && !out.is_empty());
        for (page, part) in out.chunks_exact_mut(SECTOR).enumerate() {
            part.copy_from_slice(&self.0[lba as usize + page]);
        }
        Ok(())
    }
}

fn put(b: &mut [u8], i: usize, n: u32) {
    b[i..i + 4].copy_from_slice(&n.to_le_bytes());
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |sum, &byte| {
        sum.rotate_right(1).wrapping_add(byte.into())
    })
}

impl Disk {
    fn seals(&mut self) {
        let mut sum = 0u32;
        for (i, &byte) in self.0[..11].iter().flatten().enumerate() {
            if !matches!(i, 106 | 107 | 112) {
                sum = sum.rotate_right(1).wrapping_add(byte.into());
            }
        }
        for word in self.0[11].chunks_exact_mut(4) {
            word.copy_from_slice(&sum.to_le_bytes());
        }
        self.0.copy_within(0..12, 12);
    }

    fn seal_file(&mut self) {
        let mut sum = 0u16;
        for (i, &byte) in self.0[ROOT][480..]
            .iter()
            .chain(self.0[LAST][..64].iter())
            .enumerate()
        {
            if !matches!(i, 2 | 3) {
                sum = sum.rotate_right(1).wrapping_add(byte.into());
            }
        }
        self.0[ROOT][482..484].copy_from_slice(&sum.to_le_bytes());
    }

    fn create() -> Self {
        let mut disk = Self(vec![[0; SECTOR]; SECTORS]);
        let boot = &mut disk.0[0];
        boot[..11].copy_from_slice(b"\xeb\x76\x90EXFAT   ");
        put(boot, 72, SECTORS as u32);
        put(boot, 80, FAT as u32);
        put(boot, 84, 32);
        put(boot, 88, HEAP as u32);
        put(boot, 92, (SECTORS - HEAP) as u32);
        put(boot, 96, 4);
        boot[105] = 1;
        boot[108] = 9;
        boot[110] = 1;
        for i in 0..=8 {
            disk.0[i][510..].copy_from_slice(&[0x55, 0xaa]);
        }
        disk.seals();
        let table = &mut disk.0[FAT];
        for i in [1, 2, 3, 7, 10] {
            put(table, i * 4, u32::MAX);
        }
        put(table, 0, 0xffff_fff8);
        put(table, 4 * 4, 10);
        put(table, 5 * 4, 7);
        disk.0[HEAP][..2].copy_from_slice(&[0xff, 1]);
        let upcase = &mut disk.0[HEAP + 1];
        for i in 0u8..=127 {
            upcase[i as usize * 2] = i.to_ascii_uppercase();
        }
        upcase[256..260].copy_from_slice(&[0xff, 0xff, 0x80, 0xff]);
        let sum = checksum(&upcase[..260]);
        let root = &mut disk.0[ROOT];
        root[0] = 0x81;
        put(root, 20, 2);
        put(root, 24, 500);
        root[32] = 0x82;
        put(root, 36, sum);
        put(root, 52, 3);
        put(root, 56, 260);
        for row in root[64..480].chunks_exact_mut(32) {
            row[0] = 5;
        }
        root[480..482].copy_from_slice(&[0x85, 2]);
        root[484] = 32;
        let secondary = &mut disk.0[LAST];
        secondary[..4].copy_from_slice(&[0xc0, 1, 0, 10]);
        put(secondary, 8, 515);
        put(secondary, 20, 5);
        put(secondary, 24, 520);
        secondary[32] = 0xc1;
        for (i, n) in "Résumé.exe".encode_utf16().enumerate() {
            secondary[34 + i * 2..36 + i * 2].copy_from_slice(&n.to_le_bytes());
        }
        disk.seal_file();
        disk.0[HEAP + 3].fill(42);
        disk.0[HEAP + 4].fill(15);
        disk.0[HEAP + 5].fill(86);
        disk
    }

    fn read_program(self) -> Result<[u8; 520]> {
        let mut files = Explorer::default();
        let mut disks = [Some(self)];
        files.scan(&mut disks);
        files.enter(&mut disks, 0)?;
        assert_eq!(files.view().entries().len(), 1);
        let item = files.view().entries()[0];
        assert_eq!(item.name.as_str(), "Résumé.exe");
        assert_eq!(item.kind, Kind::Executable);
        let mut bytes = [0xaa; 520];
        files.read(&mut disks, 0, &mut bytes)?;
        Ok(bytes)
    }
}

#[test]
fn fragmented_file_and_split_utf16_entry_set() {
    let bytes = Disk::create().read_program().unwrap();
    assert_eq!(bytes[..512], [42; 512]);
    assert_eq!(bytes[512..515], [86; 3]);
    assert_eq!(bytes[515..], [0; 5]);
}

#[test]
fn contiguous_file_ignores_stale_fat_and_clears_uninitialized_tail() {
    let mut disk = Disk::create();
    disk.0[LAST][1] = 3;
    disk.seal_file();
    let bytes = disk.read_program().unwrap();
    assert_eq!(bytes[512..515], [15; 3]);
    assert_eq!(bytes[515..], [0; 5]);
}

#[test]
fn dirty_volume_corrupt_metadata_and_free_clusters_are_refused() {
    for (page, pos) in [
        (0, 106),
        (2, 0),
        (11, 511),
        (12, 90),
        (23, 33),
        (HEAP + 1, 2),
        (HEAP, 0),
        (ROOT, 482),
        (LAST, 4),
        (LAST, 37),
    ] {
        let mut disk = Disk::create();
        disk.0[page][pos] ^= if page == HEAP {
            1 << 5
        } else if page == 0 {
            2
        } else {
            1
        };
        assert!(disk.read_program().is_err(), "sector {page}, byte {pos}");
    }
    let mut disk = Disk::create();
    disk.0[12][106] = 2;
    disk.0[12][112] = 21;
    disk.read_program().expect("backup flags may be stale");
}

#[test]
fn overflowing_extent_geometry_and_bad_stream_lengths_are_refused() {
    for (pos, value) in [(8, 521), (20, 1), (20, u32::MAX), (24, 514), (28, u32::MAX)] {
        let mut disk = Disk::create();
        put(&mut disk.0[LAST], pos, value);
        disk.seal_file();
        assert!(disk.read_program().is_err());
    }
    for pos in [72, 80, 84, 88, 92, 96] {
        let mut disk = Disk::create();
        put(&mut disk.0[0], pos, u32::MAX);
        disk.seals();
        assert!(disk.read_program().is_err());
    }
}

#[test]
fn exact_chain_termination_and_bitmap_required_even_when_file_is_uninitialized() {
    for (cluster, next) in [
        (5, 0),
        (5, 5),
        (5, u32::MAX),
        (7, 5),
        (7, 6),
        (4, 4),
        (10, 4),
    ] {
        let mut disk = Disk::create();
        put(&mut disk.0[FAT], cluster * 4, next);
        put(&mut disk.0[LAST], 8, 0);
        disk.seal_file();
        if cluster == 10 {
            for row in disk.0[LAST][64..].chunks_exact_mut(32) {
                row[0] = 5;
            }
        }
        assert!(disk.read_program().is_err());
    }
}
