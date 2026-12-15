mod exfat;
pub mod explorer;
mod fat;
mod fat32;
pub mod files;
mod gpt;
mod install;
mod ntfs;
mod partitions;
mod record;

pub use install::{candidate, install, recognize, Progress};
pub use record::{BootKind, Record, MAX_EFI};
pub const SECTOR: usize = 512;
pub const ESP: u64 = 2048;
pub const ESP_SECTORS: u64 = 131_072;
pub const DATA: u64 = ESP + ESP_SECTORS;
pub const MIN_SECTORS: u64 = 72 * 2048;
pub const MEDIA_SECTORS: u64 = 80 * 2048;
pub const CHUNK: usize = 64 * 1024;
pub type Id = [u8; 16];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Read,
    Write,
    Flush,
    Size,
    Occupied,
    Layout,
    Verification,
    Interrupted,
    Unsupported,
}
pub type Result<T> = core::result::Result<T, Error>;

pub trait Device {
    fn sectors(&self) -> u64;

    fn read_only(&self) -> bool {
        false
    }

    fn read(&mut self, lba: u64, data: &mut [u8]) -> Result<()>;

    fn write(&mut self, lba: u64, data: &[u8]) -> Result<()>;

    fn flush(&mut self) -> Result<()>;
}

pub fn transfer(sectors: u64, lba: u64, bytes: usize) -> Result<u64> {
    if bytes == 0 || !bytes.is_multiple_of(SECTOR) {
        return Err(Error::Size);
    }
    let count = (bytes / SECTOR) as u64;
    if count > sectors || lba > sectors - count {
        return Err(Error::Size);
    }
    Ok(count)
}

fn put16(b: &mut [u8], offset: usize, n: u16) {
    b[offset..offset + 2].copy_from_slice(&n.to_le_bytes());
}

fn put32(b: &mut [u8], offset: usize, n: u32) {
    b[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
}

fn put64(b: &mut [u8], offset: usize, n: u64) {
    b[offset..offset + 8].copy_from_slice(&n.to_le_bytes());
}
