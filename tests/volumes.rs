use lumen::storage::{
    explorer::Explorer,
    files::{Kind, Reader},
    Error, Result, SECTOR,
};
use std::collections::BTreeMap;

const MAX: u64 = 131_072;
const FAT: u64 = 32;
const SECOND: u64 = FAT + 1024;
const DATA: u64 = SECOND + 1024;

#[derive(Default)]
struct Image(BTreeMap<u64, [u8; SECTOR]>);

impl Reader for Image {
    fn sectors(&self) -> u64 {
        MAX
    }

    fn read(&mut self, start: u64, buf: &mut [u8]) -> Result<()> {
        assert_eq!(buf.len() % SECTOR, 0);
        assert!(start < MAX && start + buf.len() as u64 / SECTOR as u64 <= MAX);
        for (i, sector) in buf.chunks_exact_mut(SECTOR).enumerate() {
            sector.copy_from_slice(self.0.get(&(start + i as u64)).unwrap_or(&[0; SECTOR]));
        }
        Ok(())
    }
}

fn entry(d: &mut [u8], name: &[u8; 11], id: u16, len: u32) {
    d[..11].copy_from_slice(name);
    d[11] = if len == 0 { 16 } else { 32 };
    d[26..28].copy_from_slice(&id.to_le_bytes());
    d[28..32].copy_from_slice(&len.to_le_bytes());
}

impl Image {
    fn fat(&mut self, cluster: usize, to: u32) {
        let offset = cluster * 4;
        for start in [FAT, SECOND] {
            let mirror = self.0.entry(start).or_insert([0; SECTOR]);
            mirror[offset..offset + 4].copy_from_slice(&to.to_le_bytes());
        }
    }

    fn test_disk() -> Self {
        let mut disk = Self::default();
        let mut boot = [0; 512];
        boot[0] = 0xeb;
        boot[12] = 2;
        boot[13] = 1;
        boot[14] = 32;
        boot[16] = 2;
        boot[32..36].copy_from_slice(&(MAX as u32).to_le_bytes());
        boot[36..40].copy_from_slice(&1024u32.to_le_bytes());
        boot[44] = 2;
        boot[82..90].copy_from_slice(b"FAT32   ");
        boot[510..].copy_from_slice(&[0x55, 0xaa]);
        disk.0.insert(0, boot);
        for cluster in [2, 3, 7] {
            disk.fat(cluster, 0x0fff_ffff);
        }
        disk.fat(4, 7);
        let mut root = [0; 512];
        entry(&mut root, b"TOOLS      ", 3, 0);
        disk.0.insert(DATA, root);
        let mut dir = [0; 512];
        entry(&mut dir, b"APP     EXE", 4, 519);
        entry(&mut dir[32..], b"READ    TXT", 4, 519);
        disk.0.insert(DATA + 1, dir);
        disk.0.insert(DATA + 2, [42; 512]);
        disk.0.insert(DATA + 5, [19; 512]);
        disk
    }
}

#[test]
fn folders_and_fragmented_programs_are_opened_in_place() {
    let mut disks = [None, Some(Image::test_disk())];
    let mut files = Explorer::default();
    files.scan(&mut disks);
    assert_eq!(files.view().entries()[0].kind, Kind::Volume);
    files.enter(&mut disks, 0).unwrap();
    assert_eq!(files.view().entries()[0].kind, Kind::Folder);
    files.enter(&mut disks, 0).unwrap();
    assert!(files.view().path.as_str().ends_with("TOOLS"));
    let entries = files.view().entries();
    assert_eq!(entries[0].name.as_str(), "APP.EXE");
    assert_eq!(entries[0].kind, Kind::Executable);
    assert_eq!(entries[1].kind, Kind::Text);
    let mut bytes = [0; 519];
    files.read(&mut disks, 0, &mut bytes).unwrap();
    assert_eq!(&bytes[..512], &[42; 512]);
    assert_eq!(&bytes[512..], &[19; 7]);
    files.up(&mut disks).unwrap();
    files.up(&mut disks).unwrap();
    assert!(files.view().path.is_empty());
    assert_eq!(files.read(&mut disks, 0, &mut bytes), Err(Error::Layout));
}

#[test]
fn rejects_broken_chains_sector_sizes_and_fat_mismatch() {
    let mut files = Explorer::default();
    for invalid in [0, 1, 4, 0x0fff_fff7, 0x0fff_ffff, 130000] {
        let mut disk = Image::test_disk();
        disk.fat(4, invalid);
        let mut disks = [Some(disk)];
        files.scan(&mut disks);
        files.enter(&mut disks, 0).unwrap();
        files.enter(&mut disks, 0).unwrap();
        assert_eq!(files.read(&mut disks, 0, &mut [0; 519]), Err(Error::Layout));
    }
    let mut disk = Image::test_disk();
    disk.0.get_mut(&SECOND).unwrap()[16] ^= 1;
    let mut disks = [Some(disk)];
    files.scan(&mut disks);
    assert_eq!(files.enter(&mut disks, 0), Err(Error::Verification));
    let mut disk = Image::test_disk();
    disk.0.get_mut(&0).unwrap()[12] = 8;
    files.scan(&mut [Some(disk)]);
    assert!(files.view().entries().is_empty());
}

#[test]
fn hostile_boot_sectors_never_control_out_of_range_reads() {
    let mut files = Explorer::default();
    for pos in 0..512 {
        let mut disk = Image::test_disk();
        disk.0.get_mut(&0).unwrap()[pos] ^= 255;
        let mut disks = [Some(disk)];
        files.scan(&mut disks);
        if files.enter(&mut disks, 0).is_ok() {
            let _ = files.enter(&mut disks, 0);
            let _ = files.read(&mut disks, 0, &mut [0; 519]);
        }
    }
}
