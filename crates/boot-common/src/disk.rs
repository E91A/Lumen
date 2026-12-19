//! Minimal MBR/GPT partition scanner, OS detector, and read-only FAT32 reader for BIOS Stage 2.

use crate::config::FixedStr;
use crate::record::{Record, SECTOR};
use crate::sha256::crc32;

pub const MAX_PARTITIONS: usize = 16;

pub const ESP_GUID: [u8; 16] = [
    0x28, 0x73, 0x2a, 0xc1, 0x1f, 0xf8, 0xd2, 0x11, 0xba, 0x4b, 0x00, 0xa0, 0xc9, 0x3e, 0xc9, 0x3b,
];
pub const BASIC_DATA_GUID: [u8; 16] = [
    0xa2, 0xa0, 0xd0, 0xeb, 0xe5, 0xb9, 0x33, 0x44, 0x87, 0xc0, 0x68, 0xb6, 0xb7, 0x26, 0x99, 0xc7,
];
pub const LUMEN_DATA_GUID: [u8; 16] = [
    0x25, 0xf3, 0x1f, 0x9b, 0xdc, 0x39, 0x8e, 0x4b, 0x9f, 0x54, 0x31, 0xb6, 0xc4, 0x4f, 0xbf, 0x68,
];
pub const BIOS_BOOT_GUID: [u8; 16] = [
    0x48, 0x61, 0x68, 0x21, 0x49, 0x64, 0x6f, 0x6e, 0x74, 0x4e, 0x65, 0x65, 0x64, 0x45, 0x46, 0x49,
];
pub const LINUX_FS_GUID: [u8; 16] = [
    0xaf, 0x3d, 0xc6, 0x0f, 0x83, 0x84, 0x72, 0x47, 0x8e, 0x79, 0x3d, 0x69, 0xd8, 0x47, 0x7d, 0xe4,
];

pub trait BlockRead {
    fn read_sectors(&mut self, lba: u64, out: &mut [u8]) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Fat32,
    Ntfs,
    Linux,
    LumenData,
    Other(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partition {
    pub start_lba: u64,
    pub sectors: u64,
    pub kind: PartKind,
    pub bootable: bool,
    pub is_gpt: bool,
    pub mbr_entry: [u8; 16],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectedOs {
    Lumen(Record),
    Windows,
    Linux,
    OtherBootable,
}

fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn u64_le(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

/// Checks if a 512-byte boot sector (MBR or VBR) has executable x86 boot code + 0x55AA signature.
pub fn has_boot_code(sector: &[u8; SECTOR]) -> bool {
    if sector[510] != 0x55 || sector[511] != 0xaa {
        return false;
    }
    // Check non-zero boot code before partition table (and not Lumen's own MBR signature).
    if &sector[438..440] == b"LM" && sector[426..428] == *b"LB" {
        return false;
    }
    sector[..440].iter().any(|&b| b != 0)
}

/// Scans a disk's MBR or GPT table into `out`, returning the number of partitions found.
pub fn scan_partitions(
    dev: &mut impl BlockRead,
    out: &mut [Option<Partition>; MAX_PARTITIONS],
) -> usize {
    *out = [None; MAX_PARTITIONS];
    let mut mbr = [0u8; SECTOR];
    if !dev.read_sectors(0, &mut mbr) || mbr[510] != 0x55 || mbr[511] != 0xaa {
        return 0;
    }

    let is_gpt = mbr[446..510].chunks_exact(16).any(|e| e[4] == 0xee);
    if is_gpt {
        return scan_gpt(dev, out);
    }

    let mut count = 0;
    for chunk in mbr[446..510].chunks_exact(16) {
        let ptype = chunk[4];
        if ptype == 0 {
            continue;
        }
        let start = u64::from(u32_le(chunk, 8));
        let len = u64::from(u32_le(chunk, 12));
        if start == 0 || len == 0 {
            continue;
        }
        let kind = match ptype {
            0x0b | 0x0c | 0xef => PartKind::Fat32,
            0x07 => PartKind::Ntfs,
            0x83 => PartKind::Linux,
            0x4c => PartKind::LumenData,
            other => PartKind::Other(other),
        };
        let mut raw = [0u8; 16];
        raw.copy_from_slice(chunk);
        if count < MAX_PARTITIONS {
            out[count] = Some(Partition {
                start_lba: start,
                sectors: len,
                kind,
                bootable: chunk[0] == 0x80,
                is_gpt: false,
                mbr_entry: raw,
            });
            count += 1;
        }
    }
    count
}

fn scan_gpt(dev: &mut impl BlockRead, out: &mut [Option<Partition>; MAX_PARTITIONS]) -> usize {
    let mut hdr = [0u8; SECTOR];
    if !dev.read_sectors(1, &mut hdr) || &hdr[..8] != b"EFI PART" {
        return 0;
    }
    let hdr_size = u32_le(&hdr, 12) as usize;
    if !(92..=SECTOR).contains(&hdr_size) {
        return 0;
    }
    let saved_crc = u32_le(&hdr, 16);
    let mut copy = hdr;
    copy[16..20].fill(0);
    if crc32(&copy[..hdr_size]) != saved_crc {
        return 0;
    }
    let table_lba = u64_le(&hdr, 72);
    let num_entries = (u32_le(&hdr, 80) as usize).min(128);
    let entry_size = u32_le(&hdr, 84) as usize;
    if entry_size != 128 || table_lba < 2 {
        return 0;
    }

    let mut count = 0;
    let mut sector = [0u8; SECTOR];
    let sectors = (num_entries * 128).div_ceil(SECTOR);
    for s in 0..sectors {
        if !dev.read_sectors(table_lba + s as u64, &mut sector) {
            break;
        }
        for e in sector.chunks_exact(128) {
            if e[..16].iter().all(|&b| b == 0) {
                continue;
            }
            let first = u64_le(e, 32);
            let last = u64_le(e, 40);
            if first == 0 || last < first {
                continue;
            }
            let kind = if e[..16] == ESP_GUID {
                PartKind::Fat32
            } else if e[..16] == LUMEN_DATA_GUID {
                PartKind::LumenData
            } else if e[..16] == LINUX_FS_GUID {
                PartKind::Linux
            } else if e[..16] == BASIC_DATA_GUID {
                PartKind::Ntfs
            } else {
                PartKind::Other(0)
            };
            if count < MAX_PARTITIONS {
                out[count] = Some(Partition {
                    start_lba: first,
                    sectors: last - first + 1,
                    kind,
                    bootable: (u64_le(e, 48) & 0x4) != 0, // Legacy BIOS bootable attribute bit 2
                    is_gpt: true,
                    mbr_entry: [0; 16],
                });
                count += 1;
            }
        }
    }
    count
}

#[derive(Clone, Copy, Debug)]
pub struct Fat32 {
    pub part_lba: u64,
    pub fat_lba: u64,
    pub fat_sectors: u64,
    pub data_lba: u64,
    pub sectors_per_cluster: u64,
    pub root_cluster: u32,
    pub max_cluster: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct FatEntry {
    pub cluster: u32,
    pub size: usize,
    pub is_dir: bool,
}

fn to_83(component: &str) -> Option<[u8; 11]> {
    let mut out = [b' '; 11];
    let (base, ext) = match component.split_once('.') {
        Some((b, e)) => (b, e),
        None => (component, ""),
    };
    if base.is_empty() || base.len() > 8 || ext.len() > 3 {
        return None;
    }
    for (i, b) in base.bytes().enumerate() {
        out[i] = b.to_ascii_uppercase();
    }
    for (i, b) in ext.bytes().enumerate() {
        out[8 + i] = b.to_ascii_uppercase();
    }
    Some(out)
}

impl Fat32 {
    pub fn mount(dev: &mut impl BlockRead, part_lba: u64) -> Option<Self> {
        let mut bpb = [0u8; SECTOR];
        if !dev.read_sectors(part_lba, &mut bpb) {
            return None;
        }
        if bpb[510] != 0x55 || bpb[511] != 0xaa || u16_le(&bpb, 11) != SECTOR as u16 {
            return None;
        }
        let spc = u64::from(bpb[13]);
        let reserved = u64::from(u16_le(&bpb, 14));
        let fats = u64::from(bpb[16]);
        let fat_sectors = u64::from(u32_le(&bpb, 36));
        let root_cluster = u32_le(&bpb, 44);
        let total_sectors = u64::from(u32_le(&bpb, 32));
        if !spc.is_power_of_two()
            || spc > 128
            || reserved == 0
            || !(1..=2).contains(&fats)
            || fat_sectors == 0
            || u16_le(&bpb, 17) != 0
            || u16_le(&bpb, 22) != 0
        {
            return None;
        }
        let offset = reserved.checked_add(fats.checked_mul(fat_sectors)?)?;
        let clusters = total_sectors.checked_sub(offset)? / spc;
        if !(65525..=0x0fff_ffee).contains(&clusters) {
            return None;
        }
        Some(Self {
            part_lba,
            fat_lba: part_lba + reserved,
            fat_sectors,
            data_lba: part_lba + offset,
            sectors_per_cluster: spc,
            root_cluster,
            max_cluster: clusters as u32 + 1,
        })
    }

    fn cluster_lba(&self, cluster: u32) -> Option<u64> {
        if !(2..=self.max_cluster).contains(&cluster) {
            return None;
        }
        Some(self.data_lba + u64::from(cluster - 2) * self.sectors_per_cluster)
    }

    fn next_cluster(&self, dev: &mut impl BlockRead, cluster: u32) -> Option<Option<u32>> {
        let sector_idx = u64::from(cluster / 128);
        if sector_idx >= self.fat_sectors {
            return None;
        }
        let mut buf = [0u8; SECTOR];
        if !dev.read_sectors(self.fat_lba + sector_idx, &mut buf) {
            return None;
        }
        let val = u32_le(&buf, ((cluster % 128) * 4) as usize) & 0x0fff_ffff;
        match val {
            0x0fff_fff8..=0x0fff_ffff => Some(None),
            n if (2..=self.max_cluster).contains(&n) && n != cluster => Some(Some(n)),
            _ => None,
        }
    }

    fn find_in_dir(
        &self,
        dev: &mut impl BlockRead,
        dir_cluster: u32,
        name: &[u8; 11],
    ) -> Option<FatEntry> {
        let mut cluster = dir_cluster;
        let mut sec = [0u8; SECTOR];
        for _ in 0..256 {
            let base = self.cluster_lba(cluster)?;
            for s in 0..self.sectors_per_cluster {
                if !dev.read_sectors(base + s, &mut sec) {
                    return None;
                }
                for entry in sec.chunks_exact(32) {
                    if entry[0] == 0 {
                        return None;
                    }
                    if entry[0] == 0xe5 || entry[11] == 0x0f || (entry[11] & 0x08) != 0 {
                        continue;
                    }
                    if &entry[..11] == name {
                        let c = u32::from(u16_le(entry, 26)) | (u32::from(u16_le(entry, 20)) << 16);
                        let is_dir = (entry[11] & 0x10) != 0;
                        let size = u32_le(entry, 28) as usize;
                        return Some(FatEntry {
                            cluster: c,
                            size,
                            is_dir,
                        });
                    }
                }
            }
            cluster = self.next_cluster(dev, cluster)??;
        }
        None
    }

    pub fn lookup(&self, dev: &mut impl BlockRead, path: &str) -> Option<FatEntry> {
        let mut current = FatEntry {
            cluster: self.root_cluster,
            size: 0,
            is_dir: true,
        };
        let mut found_any = false;
        for part in path.split(['\\', '/']) {
            if part.is_empty() {
                continue;
            }
            if !current.is_dir {
                return None;
            }
            let name = to_83(part)?;
            current = self.find_in_dir(dev, current.cluster, &name)?;
            found_any = true;
        }
        found_any.then_some(current)
    }

    /// Reads an entire file into `out` (up to `out.len()` bytes), coalescing contiguous clusters.
    pub fn read_file(
        &self,
        dev: &mut impl BlockRead,
        entry: FatEntry,
        out: &mut [u8],
    ) -> Option<usize> {
        if entry.is_dir || entry.size > out.len() {
            return None;
        }
        if entry.size == 0 {
            return Some(0);
        }
        let cluster_bytes = (self.sectors_per_cluster as usize) * SECTOR;
        let mut cluster = entry.cluster;
        let mut offset = 0usize;
        let mut remaining = entry.size;
        let mut fat_cache_sec = u64::MAX;
        let mut fat_buf = [0u8; SECTOR];

        while remaining > 0 {
            let start_lba = self.cluster_lba(cluster)?;
            let mut run_clusters = 1usize;
            let next_opt: Option<u32>;

            loop {
                // Inline FAT lookup with sector cache for fast 12 MiB reads
                let fsec = u64::from(cluster / 128);
                if fsec >= self.fat_sectors {
                    return None;
                }
                if fsec != fat_cache_sec {
                    if !dev.read_sectors(self.fat_lba + fsec, &mut fat_buf) {
                        return None;
                    }
                    fat_cache_sec = fsec;
                }
                let val = u32_le(&fat_buf, ((cluster % 128) * 4) as usize) & 0x0fff_ffff;
                let nxt = match val {
                    0x0fff_fff8..=0x0fff_ffff => None,
                    n if (2..=self.max_cluster).contains(&n) && n != cluster => Some(n),
                    _ => return None,
                };
                if run_clusters * cluster_bytes >= remaining {
                    next_opt = nxt;
                    break;
                }
                let n = nxt?;
                if n == cluster + 1 && run_clusters * cluster_bytes < 64 * 1024 {
                    cluster = n;
                    run_clusters += 1;
                } else {
                    next_opt = Some(n);
                    break;
                }
            }

            let want = (run_clusters * cluster_bytes).min(remaining);
            let aligned = want / SECTOR * SECTOR;
            if aligned > 0 && !dev.read_sectors(start_lba, &mut out[offset..offset + aligned]) {
                return None;
            }
            if want > aligned {
                let mut tail = [0u8; SECTOR];
                if !dev.read_sectors(start_lba + (aligned / SECTOR) as u64, &mut tail) {
                    return None;
                }
                out[offset + aligned..offset + want].copy_from_slice(&tail[..want - aligned]);
            }
            offset += want;
            remaining -= want;
            if remaining > 0 {
                cluster = next_opt?;
            }
        }
        Some(offset)
    }

    pub fn read_record(&self, dev: &mut impl BlockRead) -> Option<Record> {
        let entry = self
            .lookup(dev, r"\EFI\LUMEN\LUMEN.CFG")
            .or_else(|| self.lookup(dev, r"\LUMEN.CFG"))?;
        if entry.size != SECTOR {
            return None;
        }
        let mut buf = [0u8; SECTOR];
        self.read_file(dev, entry, &mut buf)?;
        Record::decode(&buf)
    }
}

/// Inspects a partition to identify a bootable OS (Lumen, Windows, Linux, or generic bootable VBR).
pub fn inspect_partition(dev: &mut impl BlockRead, part: &Partition) -> Option<DetectedOs> {
    if part.kind == PartKind::LumenData {
        return None;
    }
    if let Some(fat) = Fat32::mount(dev, part.start_lba) {
        if let Some(rec) = fat.read_record(dev) {
            return Some(DetectedOs::Lumen(rec));
        }
    }
    if part.is_gpt {
        return None;
    }
    let mut vbr = [0u8; SECTOR];
    if !dev.read_sectors(part.start_lba, &mut vbr) {
        return None;
    }
    if !has_boot_code(&vbr) {
        return None;
    }
    if &vbr[3..11] == b"NTFS    " {
        return Some(DetectedOs::Windows);
    }
    if part.kind == PartKind::Linux {
        return Some(DetectedOs::Linux);
    }
    if part.bootable {
        return Some(DetectedOs::OtherBootable);
    }
    None
}

pub fn describe_bios_target(drive: u8, lba: u64, os: &str) -> FixedStr<64> {
    let mut s = FixedStr::from_text(os);
    s.push_str("  (BIOS disk 0x");
    s.push_hex_u8(drive);
    s.push_str(" LBA ");
    s.push_u64(lba);
    s.push_str(")");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    struct VecDisk(std::vec::Vec<u8>);
    impl BlockRead for VecDisk {
        fn read_sectors(&mut self, lba: u64, out: &mut [u8]) -> bool {
            let start = lba as usize * SECTOR;
            let end = start + out.len();
            if end > self.0.len() {
                return false;
            }
            out.copy_from_slice(&self.0[start..end]);
            true
        }
    }

    #[test]
    fn scans_mbr_and_detects_windows_vbr() {
        let mut disk = VecDisk(vec![0u8; 4096 * SECTOR]);
        // MBR partition 0: bootable NTFS at LBA 2048, len 1024
        disk.0[446] = 0x80;
        disk.0[446 + 4] = 0x07;
        disk.0[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
        disk.0[446 + 12..446 + 16].copy_from_slice(&1024u32.to_le_bytes());
        disk.0[510] = 0x55;
        disk.0[511] = 0xaa;

        // VBR at LBA 2048
        let vbr = 2048 * SECTOR;
        disk.0[vbr] = 0xeb;
        disk.0[vbr + 1] = 0x52;
        disk.0[vbr + 2] = 0x90;
        disk.0[vbr + 3..vbr + 11].copy_from_slice(b"NTFS    ");
        disk.0[vbr + 510] = 0x55;
        disk.0[vbr + 511] = 0xaa;

        let mut parts = [None; MAX_PARTITIONS];
        let count = scan_partitions(&mut disk, &mut parts);
        assert_eq!(count, 1);
        let p = parts[0].unwrap();
        assert_eq!(p.start_lba, 2048);
        assert_eq!(p.kind, PartKind::Ntfs);
        assert_eq!(inspect_partition(&mut disk, &p), Some(DetectedOs::Windows));
    }
}
