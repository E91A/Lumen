use lumen::storage::{
    self, BootKind, Device, Error, Progress, Record, Result, MIN_SECTORS, SECTOR,
};

struct Disk {
    bytes: Vec<u8>,
    writes: usize,
    corrupt: bool,
    failing: bool,
}

impl Disk {
    fn new() -> Self {
        Self {
            bytes: vec![0; MIN_SECTORS as usize * SECTOR],
            writes: 0,
            corrupt: false,
            failing: false,
        }
    }
}

impl Device for Disk {
    fn sectors(&self) -> u64 {
        (self.bytes.len() / SECTOR) as u64
    }

    fn read(&mut self, lba: u64, data: &mut [u8]) -> Result<()> {
        storage::transfer(self.sectors(), lba, data.len())?;
        if self.failing && lba > 100 && lba < 2000 {
            return Err(Error::Read);
        }
        let start = lba as usize * SECTOR;
        data.copy_from_slice(&self.bytes[start..start + data.len()]);
        Ok(())
    }

    fn write(&mut self, lba: u64, data: &[u8]) -> Result<()> {
        storage::transfer(self.sectors(), lba, data.len())?;
        self.writes += 1;
        let start = lba as usize * SECTOR;
        self.bytes[start..start + data.len()].copy_from_slice(data);
        if self.corrupt {
            self.bytes[start] ^= 1;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

fn source() -> (Vec<u8>, Record) {
    let mut bytes = vec![42; 123456];
    bytes[..2].copy_from_slice(b"MZ");
    let record = Record::new(BootKind::Installed, [9; 16], &bytes).unwrap();
    (bytes, record)
}

#[test]
fn installer_checks_every_sector_before_writing() {
    let (efi, record) = source();
    let mut d = Disk::new();
    for at in [0, d.bytes.len() / 2 + 5, d.bytes.len() - 1] {
        d.bytes[at] = 23;
        assert_eq!(
            storage::install(&mut d, &record, &efi, |_| true),
            Err(Error::Occupied)
        );
        assert_eq!(d.writes, 0);
        assert_eq!(d.bytes[at], 23);
        d.bytes[at] = 0;
    }
    d.failing = true;
    assert_eq!(
        storage::install(&mut d, &record, &efi, |_| true),
        Err(Error::Read)
    );
    d.failing = false;
    assert_eq!(
        storage::install(&mut d, &record, &efi, |p| !matches!(
            p,
            Progress::Checking(30..=100)
        )),
        Err(Error::Interrupted)
    );
    assert_eq!(d.writes, 0);
}

#[test]
fn partition_tables_and_boot_file_survive_ground_truth_checks() {
    let (efi, record) = source();
    let mut d = Disk::new();
    let mut steps = Vec::new();
    storage::install(&mut d, &record, &efi, |s| {
        steps.push(s);
        true
    })
    .unwrap();
    assert_eq!(steps.last(), Some(&Progress::Verifying));
    assert!(steps.contains(&Progress::Checking(100)));
    assert!(steps.contains(&Progress::Copying(100)));
    let data = &mut d.bytes;
    assert_eq!(&data[510..512], b"\x55\xaa");
    assert_eq!(&data[512..520], b"EFI PART");
    let end = data.len() - 512;
    assert_eq!(&data[end..end + 8], b"EFI PART");
    let boot = storage::ESP as usize * SECTOR;
    assert_eq!(&data[boot + 82..boot + 90], b"FAT32   ");
    let fat = boot + 32 * SECTOR;
    assert_eq!(
        &data[fat..fat + 1024 * SECTOR],
        &data[fat + 1024 * SECTOR..fat + 2048 * SECTOR]
    );
    let root = fat + 2048 * SECTOR;
    assert_eq!(
        &data[root + 2 * SECTOR + 64..root + 2 * SECTOR + 75],
        b"BOOTX64 EFI"
    );
    let payload = root + 4 * SECTOR;
    assert_eq!(&data[payload..payload + efi.len()], &efi);
    assert_eq!(
        storage::install(&mut d, &record, &efi, |_| true),
        Err(Error::Occupied)
    );
    assert!(storage::recognize(&mut d, &record).is_ok());
    d.bytes[end + 8] ^= 0x40;
    assert_eq!(storage::recognize(&mut d, &record), Err(Error::Layout));
}

#[test]
fn bad_source_and_failed_readback_cannot_publish_bootable_media() {
    let (mut efi, record) = source();
    let mut d = Disk::new();
    efi[300] ^= 1;
    assert_eq!(
        storage::install(&mut d, &record, &efi, |_| true),
        Err(Error::Verification)
    );
    assert_eq!(d.writes, 0);
    efi[300] ^= 1;
    d.corrupt = true;
    assert_eq!(
        storage::install(&mut d, &record, &efi, |_| true),
        Err(Error::Verification)
    );
    assert_eq!(d.writes, 1);
    assert!(d.bytes[..34 * 512].iter().all(|&b| b == 0));
}

#[test]
fn reject_torn_selectors_and_out_of_bounds_transfers() {
    let (_, r) = source();
    let mut cfg = r.encode();
    assert_eq!(Record::decode(&cfg), Some(r));
    for n in 0..cfg.len() {
        cfg[n] ^= 1;
        assert_eq!(Record::decode(&cfg), None);
        cfg[n] ^= 1;
    }
    assert!(storage::transfer(4096, 4095, 512).is_ok());
    for (pos, len) in [(0, 1), (u64::MAX, 512), (4095, 1024), (0, 0), (4096, 512)] {
        assert_eq!(storage::transfer(4096, pos, len), Err(Error::Size));
    }
}

#[test]
fn verify_fragmented_boot_images_across_reads() {
    let (mut bytes, record) = source();
    for size in [1, 511, storage::CHUNK, bytes.len()] {
        let mut check = record.check_image();
        for part in bytes.chunks(size) {
            assert!(check.accept(part));
        }
        assert!(check.complete());
    }
    let mut check = record.check_image();
    assert!(check.accept(&bytes[0..bytes.len() - 1]));
    assert!(!check.complete());
    let mut check = record.check_image();
    assert!(!check.accept(&[]));
    assert!(!check.accept(&bytes));
    let mut check = record.check_image();
    assert!(!check.accept(b"NZ"));
    let mut check = record.check_image();
    assert!(check.accept(b"M"));
    assert!(!check.accept(b"X"));
    assert!(!check.accept(&bytes[1..]));
    let mut check = record.check_image();
    assert!(check.accept(&bytes));
    assert!(!check.accept(b"x"));
    assert!(!check.complete());
    bytes[storage::CHUNK + 1] ^= 1;
    let mut check = record.check_image();
    for part in bytes.chunks(storage::CHUNK) {
        assert!(check.accept(part));
    }
    assert!(!check.complete());
}
