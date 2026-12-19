mod fat32;
mod partition;

#[cfg(test)]
mod tests;

use crate::config::FixedStr;
use crate::record::{Record, SECTOR};

pub use fat32::{Fat32, FatEntry};
pub use partition::{
    scan_partitions, scan_partitions_from_mbr, PartKind, Partition, BASIC_DATA_GUID,
    BIOS_BOOT_GUID, ESP_GUID, LINUX_FS_GUID, LUMEN_DATA_GUID, MAX_PARTITIONS,
};

pub trait BlockRead {
    fn read_sectors(&mut self, lba: u64, out: &mut [u8]) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectedOs<T = Record> {
    Lumen(T),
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
    u64::from(u32_le(b, off)) | (u64::from(u32_le(b, off + 4)) << 32)
}

fn has_signature(sector: &[u8; SECTOR]) -> bool {
    sector[510..] == [0x55, 0xaa]
}

pub fn has_boot_code(sector: &[u8; SECTOR]) -> bool {
    has_signature(sector)
        && !(sector[438..440] == *b"LM" && sector[426..428] == *b"LB")
        && sector[..440].iter().any(|&b| b != 0)
}

pub fn inspect_partition(dev: &mut impl BlockRead, part: &Partition) -> Option<DetectedOs> {
    inspect(dev, part, |_, record| record)
}

pub fn probe_partition(
    dev: &mut impl BlockRead,
    part: &Partition,
) -> Option<DetectedOs<(Fat32, Record)>> {
    inspect(dev, part, |fat, record| (fat, record))
}

fn inspect<T>(
    dev: &mut impl BlockRead,
    part: &Partition,
    lumen: impl FnOnce(Fat32, Record) -> T,
) -> Option<DetectedOs<T>> {
    let mut vbr = [0; SECTOR];
    if part.kind == PartKind::LumenData || !dev.read_sectors(part.start_lba, &mut vbr) {
        return None;
    }
    if let Some(fat) = Fat32::from_bpb(&vbr, part.start_lba, part.sectors) {
        if let Some(rec) = fat.read_record(dev) {
            return Some(DetectedOs::Lumen(lumen(fat, rec)));
        }
    }
    if part.is_gpt || !has_boot_code(&vbr) {
        return None;
    }
    if &vbr[3..11] == b"NTFS    " {
        return Some(DetectedOs::Windows);
    }
    if part.kind == PartKind::Linux {
        return Some(DetectedOs::Linux);
    }
    part.bootable.then_some(DetectedOs::OtherBootable)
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
