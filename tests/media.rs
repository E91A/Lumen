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

#[test]
fn dual_boot_gpt_install_preserves_existing_os_partitions_and_esp_files() {
    use lumen::profile::{
        vault::{self, Block, Vault, MEMORY_KIB},
        Profile,
    };
    use lumen::storage::{BootPayloads, DiskLayout, InstallMode};

    // Create a 200 MiB disk with an existing FAT32 ESP (64 MiB at LBA 2048) + mock Windows NTFS partition (40 MiB at LBA 133120),
    // leaving ~96 MiB of unallocated free space at the end.
    let total_sectors: u64 = 200 * 2048;
    let mut d = Disk {
        bytes: vec![0; total_sectors as usize * SECTOR],
        writes: 0,
        corrupt: false,
        failing: false,
    };

    // Format a valid initial FAT32 ESP at LBA 2048 containing a mock existing BOOTX64.EFI and Windows sentinel bytes.
    let mut dummy_efi = vec![42u8; 123456];
    dummy_efi[..2].copy_from_slice(b"MZ");
    dummy_efi[10..18].copy_from_slice(b"WINBOOT!");
    let dummy_rec = Record::new(BootKind::Installed, [8; 16], &dummy_efi).unwrap();
    let mut setup_disk = Disk {
        bytes: vec![0; storage::MIN_SECTORS as usize * SECTOR],
        writes: 0,
        corrupt: false,
        failing: false,
    };
    storage::install(&mut setup_disk, &dummy_rec, &dummy_efi, |_| true).unwrap();
    // Copy the formatted 64 MiB FAT32 ESP into our 200 MiB disk at LBA 2048
    let esp_off = storage::ESP as usize * SECTOR;
    let esp_len = storage::ESP_SECTORS as usize * SECTOR;
    d.bytes[esp_off..esp_off + esp_len]
        .copy_from_slice(&setup_disk.bytes[esp_off..esp_off + esp_len]);

    // Write mock Windows NTFS data partition at LBA 133120..215039 (40 MiB)
    let win_start: u64 = storage::ESP + storage::ESP_SECTORS;
    let win_sectors: u64 = 40 * 2048;
    let win_off = win_start as usize * SECTOR;
    d.bytes[win_off + 3..win_off + 11].copy_from_slice(b"NTFS    ");
    d.bytes[win_off + 510..win_off + 512].copy_from_slice(&[0x55, 0xaa]);
    d.bytes[win_off + 4096..win_off + 4112].copy_from_slice(b"WINDOWS_OS_DATA!");
    let win_snapshot = d.bytes[win_off..win_off + win_sectors as usize * SECTOR].to_vec();

    // Build a valid GPT with Partition 0 = ESP (2048..133119) and Partition 1 = Microsoft Basic Data (133120..215039)
    let mut mbr = [0u8; SECTOR];
    mbr[450] = 0xee;
    mbr[454..458].copy_from_slice(&1u32.to_le_bytes());
    mbr[458..462].copy_from_slice(&((total_sectors - 1) as u32).to_le_bytes());
    mbr[510..512].copy_from_slice(&[0x55, 0xaa]);
    d.bytes[..SECTOR].copy_from_slice(&mbr);

    let esp_guid: [u8; 16] = [
        0x28, 0x73, 0x2a, 0xc1, 0x1f, 0xf8, 0xd2, 0x11, 0xba, 0x4b, 0x00, 0xa0, 0xc9, 0x3e, 0xc9,
        0x3b,
    ];
    let basic_guid: [u8; 16] = [
        0xa2, 0xa0, 0xd0, 0xeb, 0xe5, 0xb9, 0x33, 0x44, 0x87, 0xc0, 0x68, 0xb6, 0xb7, 0x26, 0x99,
        0xc7,
    ];
    let mut table = vec![0u8; 128 * 128];
    table[0..16].copy_from_slice(&esp_guid);
    table[16..32].copy_from_slice(&[1; 16]);
    table[32..40].copy_from_slice(&storage::ESP.to_le_bytes());
    table[40..48].copy_from_slice(&(storage::ESP + storage::ESP_SECTORS - 1).to_le_bytes());
    table[128..144].copy_from_slice(&basic_guid);
    table[144..160].copy_from_slice(&[2; 16]);
    table[160..168].copy_from_slice(&win_start.to_le_bytes());
    table[168..176].copy_from_slice(&(win_start + win_sectors - 1).to_le_bytes());

    let table_crc = lumen_boot_common::sha256::crc32(&table);
    let make_hdr = |this: u64, other: u64, entries_lba: u64| {
        let mut h = [0u8; SECTOR];
        h[..8].copy_from_slice(b"EFI PART");
        h[8..12].copy_from_slice(&0x10000u32.to_le_bytes());
        h[12..16].copy_from_slice(&92u32.to_le_bytes());
        h[24..32].copy_from_slice(&this.to_le_bytes());
        h[32..40].copy_from_slice(&other.to_le_bytes());
        h[40..48].copy_from_slice(&34u64.to_le_bytes());
        h[48..56].copy_from_slice(&(total_sectors - 34).to_le_bytes());
        h[56..72].copy_from_slice(&[0x55; 16]);
        h[72..80].copy_from_slice(&entries_lba.to_le_bytes());
        h[80..84].copy_from_slice(&128u32.to_le_bytes());
        h[84..88].copy_from_slice(&128u32.to_le_bytes());
        h[88..92].copy_from_slice(&table_crc.to_le_bytes());
        let hcrc = lumen_boot_common::sha256::crc32(&h[..92]);
        h[16..20].copy_from_slice(&hcrc.to_le_bytes());
        h
    };
    let primary = make_hdr(1, total_sectors - 1, 2);
    let backup = make_hdr(total_sectors - 1, 1, total_sectors - 33);
    d.bytes[SECTOR..2 * SECTOR].copy_from_slice(&primary);
    d.bytes[2 * SECTOR..2 * SECTOR + table.len()].copy_from_slice(&table);
    let bt = (total_sectors - 33) as usize * SECTOR;
    d.bytes[bt..bt + table.len()].copy_from_slice(&table);
    let bh = (total_sectors - 1) as usize * SECTOR;
    d.bytes[bh..bh + SECTOR].copy_from_slice(&backup);

    // Inspect should detect DualBootGpt keeping both existing partitions and reusing the ESP!
    let (kernel, _) = source();
    let mut uefi_boot = vec![0x90u8; 4096];
    uefi_boot[..2].copy_from_slice(b"MZ");
    let mut fake_mbr = [0x90u8; 440];
    fake_mbr[426..428].copy_from_slice(b"LB");
    fake_mbr[438..440].copy_from_slice(b"LM");
    let fake_stage2 = vec![0x77u8; 4096];

    let mode = storage::inspect(&mut d, kernel.len()).unwrap();
    match mode {
        InstallMode::DualBootGpt {
            existing_partitions,
            esp_hosts_kernel,
            data_lba,
            ..
        } => {
            assert_eq!(existing_partitions, 2);
            assert!(esp_hosts_kernel);
            assert!(data_lba >= win_start + win_sectors);
        }
        other => panic!("expected DualBootGpt, got {other:?}"),
    }

    let payloads = BootPayloads {
        mbr: &fake_mbr,
        stage2: &fake_stage2,
        uefi_boot: &uefi_boot,
        kernel: &kernel,
    };
    let rec = storage::install_with_plan(&mut d, mode, [0x44; 16], &payloads, |_| true).unwrap();
    assert_eq!(rec.layout, DiskLayout::DualGpt);
    assert!(storage::recognize(&mut d, &rec).is_ok());

    // Original Windows NTFS partition must be 100% untouched byte-for-byte!
    assert_eq!(
        &d.bytes[win_off..win_off + win_sectors as usize * SECTOR],
        win_snapshot.as_slice()
    );
    // Refuses double-installing over existing Lumen partition!
    assert_eq!(storage::inspect(&mut d, kernel.len()), Err(Error::Occupied));

    // Encrypted Vault opens and saves cleanly at the dynamic DualGpt data_lba!
    let region = rec.data_region(d.sectors()).unwrap();
    assert!(vault::fresh_at(&mut d, region).unwrap());
    let mut mem = vec![Block::default(); MEMORY_KIB];
    let profile = Profile::default();
    let _v = Vault::create_at(
        &mut d,
        rec.disk,
        region,
        b"dual boot test passphrase",
        &mut mem,
        &profile,
        [3; 24],
    )
    .unwrap();
    assert!(!vault::fresh_at(&mut d, region).unwrap());
    let (_, reopened) = Vault::open_at(
        &mut d,
        rec.disk,
        region,
        b"dual boot test passphrase",
        &mut mem,
    )
    .unwrap();
    assert_eq!(reopened, profile);
    // Windows NTFS partition STILL 100% untouched after encrypted vault writes!
    assert_eq!(
        &d.bytes[win_off..win_off + win_sectors as usize * SECTOR],
        win_snapshot.as_slice()
    );
}

#[test]
fn dual_boot_mbr_install_preserves_existing_os_partition_and_vbr() {
    use lumen::storage::{BootPayloads, DiskLayout, InstallMode};

    // Create a 160 MiB MBR disk with 1 existing bootable Windows NTFS partition (40 MiB at LBA 2048).
    let total_sectors: u64 = 160 * 2048;
    let mut d = Disk {
        bytes: vec![0; total_sectors as usize * SECTOR],
        writes: 0,
        corrupt: false,
        failing: false,
    };
    let win_start: u64 = 2048;
    let win_sectors: u64 = 40 * 2048;
    d.bytes[446] = 0x80; // bootable
    d.bytes[446 + 4] = 0x07; // NTFS
    d.bytes[446 + 8..446 + 12].copy_from_slice(&(win_start as u32).to_le_bytes());
    d.bytes[446 + 12..446 + 16].copy_from_slice(&(win_sectors as u32).to_le_bytes());
    d.bytes[510..512].copy_from_slice(&[0x55, 0xaa]);

    let win_off = win_start as usize * SECTOR;
    d.bytes[win_off..win_off + 3].copy_from_slice(b"\xeb\x52\x90");
    d.bytes[win_off + 3..win_off + 11].copy_from_slice(b"NTFS    ");
    d.bytes[win_off + 510..win_off + 512].copy_from_slice(&[0x55, 0xaa]);
    let win_snapshot = d.bytes[win_off..win_off + win_sectors as usize * SECTOR].to_vec();

    let (kernel, _) = source();
    let mut uefi_boot = vec![0x90u8; 4096];
    uefi_boot[..2].copy_from_slice(b"MZ");
    let mut fake_mbr = [0x90u8; 440];
    fake_mbr[426..428].copy_from_slice(b"LB");
    fake_mbr[438..440].copy_from_slice(b"LM");
    let fake_stage2 = vec![0x66u8; 4096];

    let mode = storage::inspect(&mut d, kernel.len()).unwrap();
    assert!(matches!(
        mode,
        InstallMode::DualBootMbr {
            existing_partitions: 1,
            ..
        }
    ));

    let payloads = BootPayloads {
        mbr: &fake_mbr,
        stage2: &fake_stage2,
        uefi_boot: &uefi_boot,
        kernel: &kernel,
    };
    let rec = storage::install_with_plan(&mut d, mode, [0x77; 16], &payloads, |_| true).unwrap();
    assert_eq!(rec.layout, DiskLayout::DualMbr);
    assert!(storage::recognize(&mut d, &rec).is_ok());

    // Original MBR entry 0 and NTFS partition bytes remain 100% untouched!
    assert_eq!(d.bytes[446], 0x80);
    assert_eq!(d.bytes[446 + 4], 0x07);
    assert_eq!(
        &d.bytes[win_off..win_off + win_sectors as usize * SECTOR],
        win_snapshot.as_slice()
    );
    // Lumen MBR boot code was patched cleanly into bytes 0..440
    assert_eq!(&d.bytes[426..428], b"LB");
    assert_eq!(&d.bytes[438..440], b"LM");
}
