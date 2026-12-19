use super::*;
use crate::{sha256::crc32, BootKind};
use std::{vec, vec::Vec};

const FAT: usize = 32;
const DATA: usize = FAT + 2 * 1024;
const EOC: u32 = 0x0fff_ffff;

struct Disk {
    bytes: Vec<u8>,
    reads: Vec<(u64, usize)>,
}

impl Disk {
    fn new(sectors: usize) -> Self {
        Self {
            bytes: vec![0; sectors * SECTOR],
            reads: Vec::new(),
        }
    }

    fn sector(&mut self, lba: usize) -> &mut [u8] {
        &mut self.bytes[lba * SECTOR..(lba + 1) * SECTOR]
    }

    fn fat32(data_sectors: usize) -> Self {
        let mut disk = Self::new(DATA + data_sectors);
        let bpb = disk.sector(0);
        bpb[11..13].copy_from_slice(&(SECTOR as u16).to_le_bytes());
        bpb[13] = 1;
        bpb[14..16].copy_from_slice(&(FAT as u16).to_le_bytes());
        bpb[16] = 2;
        bpb[32..36].copy_from_slice(&131072u32.to_le_bytes());
        bpb[36..40].copy_from_slice(&1024u32.to_le_bytes());
        bpb[44..48].copy_from_slice(&2u32.to_le_bytes());
        bpb[510..].copy_from_slice(&[0x55, 0xaa]);
        disk
    }

    fn link(&mut self, cluster: u32, next: u32) {
        let offset = FAT * SECTOR + cluster as usize * 4;
        self.bytes[offset..offset + 4].copy_from_slice(&next.to_le_bytes());
    }

    fn gpt(entries: u32) -> Self {
        let sectors = (entries as usize * 128).div_ceil(SECTOR).max(32);
        let mut disk = Self::new(2 + sectors);
        let mbr = disk.sector(0);
        mbr[450] = 0xee;
        mbr[510..].copy_from_slice(&[0x55, 0xaa]);
        let table = &mut disk.bytes[2 * SECTOR..];
        let last = (entries - 1) as usize * 128;
        table[last..last + 16].copy_from_slice(&ESP_GUID);
        table[last + 32..last + 40].copy_from_slice(&2048u64.to_le_bytes());
        table[last + 40..last + 48].copy_from_slice(&4095u64.to_le_bytes());
        let header = disk.sector(1);
        header[..8].copy_from_slice(b"EFI PART");
        header[8..12].copy_from_slice(&0x10000u32.to_le_bytes());
        header[12..16].copy_from_slice(&92u32.to_le_bytes());
        header[24..32].copy_from_slice(&1u64.to_le_bytes());
        header[32..40].copy_from_slice(&8191u64.to_le_bytes());
        header[40..48].copy_from_slice(&(2 + sectors as u64).to_le_bytes());
        header[48..56].copy_from_slice(&(8190 - sectors as u64).to_le_bytes());
        header[72..80].copy_from_slice(&2u64.to_le_bytes());
        header[80..84].copy_from_slice(&entries.to_le_bytes());
        header[84..88].copy_from_slice(&128u32.to_le_bytes());
        disk.update_gpt_checksums();
        disk
    }

    fn update_gpt_checksums(&mut self) {
        let bytes = u32_le(self.sector(1), 80) as usize * 128;
        let checksum = crc32(&self.bytes[2 * SECTOR..2 * SECTOR + bytes]);
        let header = self.sector(1);
        header[16..20].fill(0);
        header[88..92].copy_from_slice(&checksum.to_le_bytes());
        let checksum = crc32(&header[..92]);
        header[16..20].copy_from_slice(&checksum.to_le_bytes());
    }
}

impl BlockRead for Disk {
    fn read_sectors(&mut self, lba: u64, out: &mut [u8]) -> bool {
        assert!(!out.is_empty() && out.len().is_multiple_of(SECTOR));
        self.reads.push((lba, out.len() / SECTOR));
        let start = lba as usize * SECTOR;
        let Some(data) = self.bytes.get(start..start + out.len()) else {
            return false;
        };
        out.copy_from_slice(data);
        true
    }
}

fn file(cluster: u32, size: usize) -> FatEntry {
    FatEntry {
        cluster,
        size,
        is_dir: false,
    }
}

fn esp() -> Partition {
    Partition {
        start_lba: 0,
        sectors: 131072,
        kind: PartKind::Fat32,
        bootable: true,
        is_gpt: false,
        mbr_entry: [0; 16],
    }
}

#[test]
fn scans_mbr_and_detects_windows_with_one_vbr_read() {
    let mut disk = Disk::new(3);
    let mbr = disk.sector(0);
    mbr[446] = 0x80;
    mbr[450] = 0x07;
    mbr[454..458].copy_from_slice(&2u32.to_le_bytes());
    mbr[458..462].copy_from_slice(&1024u32.to_le_bytes());
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    let vbr = disk.sector(2);
    vbr[..11].copy_from_slice(b"\xeb\x52\x90NTFS    ");
    vbr[510..].copy_from_slice(&[0x55, 0xaa]);

    let mut parts = [None; MAX_PARTITIONS];
    assert_eq!(scan_partitions(&mut disk, &mut parts), 1);
    let part = parts[0].unwrap();
    assert_eq!(part.start_lba, 2);
    assert_eq!(part.kind, PartKind::Ntfs);
    assert_eq!(
        inspect_partition(&mut disk, &part),
        Some(DetectedOs::Windows)
    );
    assert_eq!(disk.reads, [(0, 1), (2, 1)]);
}

#[test]
fn reads_a_complete_gpt_in_one_batch_and_checks_both_crcs() {
    let mut disk = Disk::gpt(128);
    let mbr = *disk.bytes.first_chunk::<SECTOR>().unwrap();
    let mut parts = [None; MAX_PARTITIONS];
    assert_eq!(scan_partitions_from_mbr(&mut disk, &mbr, &mut parts), 1);
    assert_eq!(disk.reads, [(1, 1), (2, 32)]);
    let part = parts[0].unwrap();
    assert_eq!(part.kind, PartKind::Fat32);
    assert_eq!(part.sectors, 2048);
    disk.sector(2)[0] ^= 1;
    assert_eq!(scan_partitions(&mut disk, &mut parts), 0);
    assert!(parts.iter().all(Option::is_none));
    disk.sector(2)[0] ^= 1;
    disk.sector(1)[16] ^= 1;
    assert_eq!(scan_partitions(&mut disk, &mut parts), 0);
}

#[test]
fn streams_extended_gpt_and_verifies_the_tail_even_after_filling_all_slots() {
    let mut disk = Disk::gpt(257);
    let mut parts = [None; MAX_PARTITIONS];
    assert_eq!(scan_partitions(&mut disk, &mut parts), 1);
    assert_eq!(parts[0].unwrap().start_lba, 2048);
    assert_eq!(disk.reads, [(0, 1), (1, 1), (2, 32), (34, 32), (66, 1)]);

    for i in 0..MAX_PARTITIONS {
        let start = 1024 + i as u64;
        let entry = &mut disk.bytes[2 * SECTOR + i * 128..];
        entry[..16].copy_from_slice(&LINUX_FS_GUID);
        entry[32..40].copy_from_slice(&start.to_le_bytes());
        entry[40..48].copy_from_slice(&start.to_le_bytes());
    }
    disk.update_gpt_checksums();
    assert_eq!(scan_partitions(&mut disk, &mut parts), MAX_PARTITIONS);
    assert_eq!(parts[0].unwrap().kind, PartKind::Linux);
    disk.sector(66)[100] ^= 1;
    assert_eq!(scan_partitions(&mut disk, &mut parts), 0);
    assert!(parts.iter().all(Option::is_none));
    disk.bytes.truncate(66 * SECTOR);
    assert_eq!(scan_partitions(&mut disk, &mut parts), 0);
    assert!(parts.iter().all(Option::is_none));
}

#[test]
fn bounds_gpt_work_before_reading_the_table() {
    let mut parts = [None; MAX_PARTITIONS];
    assert_eq!(scan_partitions(&mut Disk::gpt(4096), &mut parts), 1);
    let mut oversized = Disk::gpt(4097);
    assert_eq!(scan_partitions(&mut oversized, &mut parts), 0);
    assert_eq!(oversized.reads, [(0, 1), (1, 1)]);
    assert!(parts.iter().all(Option::is_none));
}

#[test]
fn ignores_gpt_padding_and_rejects_truncated_tables() {
    let mut disk = Disk::gpt(5);
    disk.sector(3).copy_within(..128, 128);
    let mut parts = [None; MAX_PARTITIONS];
    assert_eq!(scan_partitions(&mut disk, &mut parts), 1);
    disk.bytes.truncate(3 * SECTOR);
    assert_eq!(scan_partitions(&mut disk, &mut parts), 0);
    assert!(parts.iter().all(Option::is_none));
}

#[test]
fn validates_fat_geometry_and_active_copy() {
    let mut disk = Disk::fat32(0);
    let bpb = disk.sector(0);
    let mut part = esp();
    part.sectors -= 1;
    bpb[40] = 0x81;
    assert!(Fat32::mount_partition(&mut disk, &part).is_none());
    assert_eq!(
        Fat32::mount(&mut disk, 0).unwrap().fat_lba,
        FAT as u64 + 1024
    );
    disk.sector(0)[40] = 0x82;
    assert!(Fat32::mount(&mut disk, 0).is_none());
    disk.sector(0)[40] = 0;
    disk.sector(0)[44] = 1;
    assert!(Fat32::mount(&mut disk, 0).is_none());
    disk.sector(0)[44] = 2;
    disk.sector(0)[36..40].copy_from_slice(&1u32.to_le_bytes());
    assert!(Fat32::mount(&mut disk, 0).is_none());
}

#[test]
fn coalesces_two_mib_across_fat_windows() {
    const CLUSTERS: usize = 4096;
    let mut disk = Disk::fat32(CLUSTERS + 4);
    for i in 0..CLUSTERS {
        let cluster = i as u32 + 6;
        disk.link(cluster, if i + 1 == CLUSTERS { EOC } else { cluster + 1 });
        disk.sector(DATA + 4 + i).fill((i % 251) as u8);
    }
    let fat = Fat32::mount(&mut disk, 0).unwrap();
    disk.reads.clear();
    let mut out = vec![0; CLUSTERS * SECTOR];
    let entry = file(6, out.len());
    assert_eq!(fat.read_file(&mut disk, entry, &mut out), Some(entry.size));
    assert_eq!(disk.reads, [(32, 32), (64, 1), (2084, CLUSTERS)]);
    assert_eq!(out, disk.bytes[(DATA + 4) * SECTOR..]);
}

#[test]
fn fragmented_chains_allow_header_reads_and_preserve_tail_bytes() {
    let mut disk = Disk::fat32(4);
    disk.link(2, 4);
    disk.link(4, 5);
    disk.link(5, 3);
    disk.link(3, EOC);
    for i in 0..4 {
        disk.sector(DATA + i).fill(i as u8 + 2);
    }
    let fat = Fat32::mount(&mut disk, 0).unwrap();
    let entry = file(2, 3 * SECTOR + 13);
    let mut out = [0xaa; 4 * SECTOR];
    assert_eq!(fat.read_file(&mut disk, entry, &mut out[..SECTOR]), None);
    assert_eq!(
        fat.read_prefix(&mut disk, entry, &mut out[..SECTOR]),
        Some(SECTOR)
    );
    assert_eq!(out[..SECTOR], [2; SECTOR]);
    assert_eq!(out[SECTOR..], [0xaa; SECTOR * 3]);
    disk.reads.clear();
    assert_eq!(fat.read_file(&mut disk, entry, &mut out), Some(entry.size));
    assert_eq!(disk.reads, [(32, 1), (2080, 1), (2082, 2), (2081, 1)]);
    assert_eq!(out[SECTOR..2 * SECTOR], [4; SECTOR]);
    assert_eq!(out[2 * SECTOR..3 * SECTOR], [5; SECTOR]);
    assert_eq!(out[3 * SECTOR..entry.size], [3; 13]);
    assert_eq!(out[entry.size..], [0xaa; SECTOR - 13]);
}

#[test]
fn rejects_short_bad_and_cyclic_chains() {
    let mut disk = Disk::fat32(2);
    let fat = Fat32::mount(&mut disk, 0).unwrap();
    let mut out = [0; 2 * SECTOR];
    let entry = file(2, out.len());
    for invalid in [0, 1, 2, EOC, 0x0fff_fff7, fat.max_cluster + 1] {
        disk.link(2, invalid);
        assert!(fat.read_file(&mut disk, entry, &mut out).is_none());
    }
    disk.link(2, 3);
    disk.link(3, 2);
    assert!(fat.read_file(&mut disk, entry, &mut out).is_none());
    disk.reads.clear();
    let mut large = [0; 128 * SECTOR];
    assert!(fat
        .read_file(&mut disk, file(2, large.len()), &mut large)
        .is_none());
    assert_eq!(disk.reads.len(), 2);
    disk.link(3, EOC);
    disk.bytes.truncate((DATA + 1) * SECTOR);
    assert!(fat.read_file(&mut disk, entry, &mut out).is_none());
}

#[test]
fn prefixes_distinguish_cluster_boundaries_from_end_of_file() {
    let mut disk = Disk::fat32(4);
    disk.sector(0)[13] = 2;
    disk.sector(0)[32..36].copy_from_slice(&140000u32.to_le_bytes());
    let fat = Fat32::mount(&mut disk, 0).unwrap();
    let mut out = [0; SECTOR];
    disk.link(2, EOC);
    assert_eq!(
        fat.read_prefix(&mut disk, file(2, SECTOR + 1), &mut out),
        Some(SECTOR)
    );
    assert_eq!(
        fat.read_prefix(&mut disk, file(2, 2 * SECTOR + 1), &mut out),
        None
    );
    disk.link(2, 3);
    disk.link(3, EOC);
    assert_eq!(
        fat.read_prefix(&mut disk, file(2, 2 * SECTOR + 1), &mut out),
        Some(SECTOR)
    );
}

#[test]
fn finds_record_in_nested_efi_directory() {
    let mut disk = Disk::fat32(4);
    let mut image = [0; SECTOR];
    image[..2].copy_from_slice(b"MZ");
    let record = Record::new(BootKind::Setup, [1; 16], &image).unwrap();
    for (i, name) in [b"EFI        ", b"LUMEN      ", b"LUMEN   CFG"]
        .iter()
        .enumerate()
    {
        let sector = disk.sector(DATA + i);
        sector[0] = 0xe5;
        let leaf = &mut sector[32..64];
        leaf[..11].copy_from_slice(*name);
        leaf[11] = if i < 2 { 0x10 } else { 0x20 };
        leaf[26] = i as u8 + 3;
    }
    disk.sector(DATA + 2)[60..64].copy_from_slice(&(SECTOR as u32).to_le_bytes());
    disk.link(5, EOC);
    disk.sector(DATA + 3).copy_from_slice(&record.encode());
    let Some(DetectedOs::Lumen((fat, found))) = probe_partition(&mut disk, &esp()) else {
        panic!("missing Lumen volume");
    };
    assert_eq!(found, record);
    assert_eq!(disk.reads.iter().filter(|(lba, _)| *lba == 0).count(), 1);
    assert_eq!(
        fat.lookup(&mut disk, "efi/lumen/lumen.cfg")
            .unwrap()
            .cluster,
        5
    );
}
