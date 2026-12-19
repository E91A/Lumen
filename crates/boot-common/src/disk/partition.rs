use super::{has_signature, u32_le, u64_le, BlockRead, SECTOR};
use crate::sha256::{crc32, crc32_extend};

const GPT_ENTRY_BYTES: usize = 128;
const GPT_MAX_ENTRIES: usize = 4096;
const GPT_WINDOW_BYTES: usize = 16 * 1024;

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

pub fn scan_partitions(
    dev: &mut impl BlockRead,
    out: &mut [Option<Partition>; MAX_PARTITIONS],
) -> usize {
    let mut mbr = [0; SECTOR];
    if !dev.read_sectors(0, &mut mbr) {
        out.fill(None);
        return 0;
    }
    scan_partitions_from_mbr(dev, &mbr, out)
}

pub fn scan_partitions_from_mbr(
    dev: &mut impl BlockRead,
    mbr: &[u8; SECTOR],
    out: &mut [Option<Partition>; MAX_PARTITIONS],
) -> usize {
    out.fill(None);
    if !has_signature(mbr) {
        return 0;
    }
    let (entries, _) = mbr[446..510].as_chunks::<16>();
    if entries.iter().any(|e| e[4] == 0xee) {
        return scan_gpt(dev, out);
    }
    let mut count = 0;
    for entry in entries {
        let start_lba = u64::from(u32_le(entry, 8));
        let sectors = u64::from(u32_le(entry, 12));
        if start_lba == 0 || sectors == 0 {
            continue;
        }
        let kind = match entry[4] {
            0 => continue,
            0x0b | 0x0c | 0xef => PartKind::Fat32,
            0x07 => PartKind::Ntfs,
            0x83 => PartKind::Linux,
            0x4c => PartKind::LumenData,
            other => PartKind::Other(other),
        };
        out[count] = Some(Partition {
            start_lba,
            sectors,
            kind,
            bootable: entry[0] == 0x80,
            is_gpt: false,
            mbr_entry: *entry,
        });
        count += 1;
    }
    count
}

fn scan_gpt(dev: &mut impl BlockRead, out: &mut [Option<Partition>; MAX_PARTITIONS]) -> usize {
    let mut header = [0; SECTOR];
    if !dev.read_sectors(1, &mut header) || &header[..8] != b"EFI PART" {
        return 0;
    }
    let header_size = u32_le(&header, 12) as usize;
    let checksum = u32_le(&header, 16);
    header[16..20].fill(0);
    if !(92..=SECTOR).contains(&header_size)
        || crc32(&header[..header_size]) != checksum
        || u64_le(&header, 24) != 1
    {
        return 0;
    }

    let first = u64_le(&header, 40);
    let last = u64_le(&header, 48);
    let table_lba = u64_le(&header, 72);
    let entries = u32_le(&header, 80) as usize;
    if !(1..=GPT_MAX_ENTRIES).contains(&entries)
        || u32_le(&header, 84) as usize != GPT_ENTRY_BYTES
        || table_lba < 2
        || first > last
        || last >= u64_le(&header, 32)
    {
        return 0;
    }
    let bytes = entries * GPT_ENTRY_BYTES;
    if first.saturating_sub(table_lba) < bytes.div_ceil(SECTOR) as u64 {
        return 0;
    }

    let mut table = [0; GPT_WINDOW_BYTES];
    let mut table_crc = 0;
    let mut count = 0;
    for offset in (0..bytes).step_by(GPT_WINDOW_BYTES) {
        let lba = table_lba + (offset / SECTOR) as u64;
        let len = (bytes - offset).min(GPT_WINDOW_BYTES);
        if !dev.read_sectors(lba, &mut table[..len.next_multiple_of(SECTOR)]) {
            out[..count].fill(None);
            return 0;
        }
        table_crc = crc32_extend(table_crc, &table[..len]);
        for entry in table[..len].chunks_exact(GPT_ENTRY_BYTES) {
            if count == out.len() {
                break;
            }
            if let Some(partition) = gpt_partition(entry, first, last) {
                out[count] = Some(partition);
                count += 1;
            }
        }
    }
    if table_crc != u32_le(&header, 88) {
        out[..count].fill(None);
        return 0;
    }
    count
}

fn gpt_partition(entry: &[u8], first: u64, last: u64) -> Option<Partition> {
    let start = u64_le(entry, 32);
    let end = u64_le(entry, 40);
    if entry[..16] == [0; 16] || start < first || end < start || end > last {
        return None;
    }
    let kind = if entry[..16] == ESP_GUID {
        PartKind::Fat32
    } else if entry[..16] == LUMEN_DATA_GUID {
        PartKind::LumenData
    } else if entry[..16] == LINUX_FS_GUID {
        PartKind::Linux
    } else if entry[..16] == BASIC_DATA_GUID {
        PartKind::Ntfs
    } else {
        PartKind::Other(0)
    };
    Some(Partition {
        start_lba: start,
        sectors: end - start + 1,
        kind,
        bootable: u64_le(entry, 48) & 4 != 0,
        is_gpt: true,
        mbr_entry: [0; 16],
    })
}
