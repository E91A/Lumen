use super::*;
use std::vec;

struct Medium;
impl Reader for Medium {
    fn sectors(&self) -> u64 {
        256
    }

    fn read(&mut self, lba: u64, out: &mut [u8]) -> Result<()> {
        assert!(lba < 256 && !out.is_empty() && out.len().is_multiple_of(SECTOR));
        for (i, chunk) in out.chunks_exact_mut(SECTOR).enumerate() {
            let n = lba + i as u64;
            assert!(n < 256);
            chunk.fill(n as u8);
        }
        Ok(())
    }
}

fn volume() -> Volume {
    Volume {
        start: 0,
        clusters: 256,
        sectors_per_cluster: 1,
        mft: 4,
        record_size: 1024,
        index_size: 4096,
        label: Name::new(),
    }
}

fn attribute() -> [u8; 80] {
    let mut raw = [0; 80];
    raw[8] = 1;
    raw[24] = 2;
    raw[32] = 64;
    raw[40..48].copy_from_slice(&1536u64.to_le_bytes());
    raw[48..56].copy_from_slice(&1200u64.to_le_bytes());
    raw[56..64].copy_from_slice(&1027u64.to_le_bytes());
    raw[64..71].copy_from_slice(&[0x11, 2, 20, 0x11, 1, 0xf4, 0]);
    raw
}

#[test]
fn negative_relative_runs_partial_sector_and_initialized_limit() {
    let v = volume();
    let runs = Runs::parse(&v, &attribute(), 64).unwrap();
    let mut bytes = [0xff; 700];
    runs.read(&mut Medium, &v, 500, &mut bytes).unwrap();
    assert_eq!(bytes[..12], [20; 12]);
    assert_eq!(bytes[12..524], [21; 512]);
    assert_eq!(bytes[524..527], [8; 3]);
    assert_eq!(bytes[527..], [0; 173]);
    assert_eq!(
        runs.read(&mut Medium, &v, u64::MAX, &mut bytes),
        Err(Error::Size)
    );
}

#[test]
fn invalid_mapping_pairs_never_reach_the_driver() {
    for (pos, value) in [
        (12, 1),
        (24, 3),
        (40, 1),
        (55, 0xff),
        (63, 1),
        (64, 1),
        (64, 0x91),
        (65, 0),
        (66, 255),
        (67, 0),
        (69, 0),
        (69, 1),
        (69, 0x80),
        (70, 0xff),
    ] {
        let mut raw = attribute();
        raw[pos] = value;
        assert!(Runs::parse(&volume(), &raw, 64).is_err(), "byte {pos}");
    }
    for n in 0..71 {
        assert!(Runs::parse(&volume(), &attribute()[..n], 64).is_err());
    }
}

#[test]
fn update_sequence_validates_each_sector_and_restores_trailers() {
    let mut file = [0u8; 1024];
    file[..4].copy_from_slice(b"FILE");
    file[4] = 48;
    file[6] = 3;
    file[48..54].copy_from_slice(&[17, 23, 1, 2, 3, 4]);
    file[510..512].copy_from_slice(&[17, 23]);
    file[1022..].copy_from_slice(&[17, 23]);
    for pos in [4, 6, 48, 510, 1023] {
        let mut bad = file;
        bad[pos] ^= 1;
        assert!(record::restore(&mut bad, b"FILE", 42).is_err());
    }
    assert_eq!(record::restore(&mut file, b"FILE", 42), Ok(54));
    assert_eq!(file[510..512], [1, 2]);
    assert_eq!(file[1022..], [3, 4]);
}

#[test]
fn invalid_block_sizes_are_rejected_before_allocation() {
    assert_eq!(block_size(0xf6, 4096, MAX_RECORD), Ok(1024));
    assert_eq!(block_size(1, 4096, MAX_INDEX), Ok(4096));
    for n in [0, 3, 0x80, 0xff, 0xf0] {
        assert!(block_size(n, 4096, MAX_INDEX).is_err());
    }
}

#[test]
#[ignore = "run python tools/ntfs_fixture.py --inspect first"]
fn independent_volume() {
    struct Image(std::fs::File);
    impl Reader for Image {
        fn sectors(&self) -> u64 {
            self.0.metadata().unwrap().len() / 512
        }

        fn read(&mut self, lba: u64, out: &mut [u8]) -> Result<()> {
            use std::io::{Read, Seek, SeekFrom};
            assert!(lba < self.sectors() && out.len().is_multiple_of(512));
            self.0.seek(SeekFrom::Start(lba * 512)).unwrap();
            self.0.read_exact(out).unwrap();
            Ok(())
        }
    }
    let mut disk = Image(std::fs::File::open("out/ntfs-test.img").unwrap());
    let mut boot = [0; 512];
    disk.read(0, &mut boot).unwrap();
    let range = Range {
        start: 0,
        len: disk.sectors(),
    };
    let v = Volume::mount(&mut disk, range, &boot).expect("mount NTFS");
    let list = v.read_dir(&mut disk, None).expect("root");
    assert_eq!(list.entries().len(), 1);
    let list = v
        .read_dir(&mut disk, Some(list.entries()[0]))
        .expect("TOOLS");
    assert_eq!(list.entries().len(), 73);
    for entry in list.entries() {
        let mut bytes = vec![0; entry.size];
        v.read_file(&mut disk, *entry, &mut bytes).unwrap();
        if entry.kind == Kind::Executable {
            assert_eq!(&bytes[..2], b"MZ");
        } else {
            assert!(std::str::from_utf8(&bytes).is_ok());
        }
    }
}
