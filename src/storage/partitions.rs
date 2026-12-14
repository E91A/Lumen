use super::files::{u16_at, u32_at, u64_at, Block, Reader};
use crate::{
    checksum::crc32,
    storage::{gpt, Error, Result, SECTOR},
};

const BASIC_DATA: [u8; 16] = [
    0xa2, 0xa0, 0xd0, 0xeb, 0xe5, 0xb9, 0x33, 0x44, 0x87, 0xc0, 0x68, 0xb6, 0xb7, 0x26, 0x99, 0xc7,
];
const LIMIT: usize = 16;

#[derive(Clone, Copy, Default)]
pub(super) struct Range {
    pub start: u64,
    pub len: u64,
}

#[derive(Default)]
pub(super) struct Partitions {
    items: [Range; LIMIT],
    count: usize,
}

impl Partitions {
    fn add(&mut self, drive_size: u64, start: u64, len: u64) -> Result<()> {
        if len == 0 || len > drive_size || start > drive_size - len {
            return Err(Error::Layout);
        }
        let end = start + len;
        if self
            .items()
            .iter()
            .any(|r| r.start < end && start < r.start + r.len)
        {
            return Err(Error::Layout);
        }
        let slot = self.items.get_mut(self.count).ok_or(Error::Size)?;
        *slot = Range { start, len };
        self.count += 1;
        Ok(())
    }

    pub fn items(&self) -> &[Range] {
        &self.items[..self.count]
    }

    pub fn scan(d: &mut impl Reader) -> Result<Self> {
        let mut sector = [0; SECTOR];
        d.read(0, &mut sector)?;
        let mut list = Self::default();

        if &sector[3..11] == b"NTFS    " && u16_at(&sector, 11) == 512 {
            list.add(d.sectors(), 0, d.sectors())?;
            return Ok(list);
        }
        if sector[510..] != [0x55, 0xaa] {
            return Ok(list);
        }
        if matches!(sector[0], 0xeb | 0xe9)
            && ((u16_at(&sector, 11) == 512 && &sector[82..90] == b"FAT32   ")
                || &sector[3..11] == b"EXFAT   ")
        {
            list.add(d.sectors(), 0, d.sectors())?;
            return Ok(list);
        }
        let entries = sector[446..510].chunks_exact(16);
        if entries.clone().any(|ent| ent[4] == 0xee) {
            return Self::gpt(d, &mut sector);
        }
        for entry in entries {
            if !matches!(entry[4], 0x07 | 0x0b | 0x0c) || !matches!(entry[0], 0 | 0x80) {
                continue;
            }
            let start = u64::from(u32_at(entry, 8));
            if start == 0 {
                return Err(Error::Layout);
            }
            list.add(d.sectors(), start, u64::from(u32_at(entry, 12)))?;
        }
        Ok(list)
    }

    fn gpt(d: &mut impl Reader, h: &mut Block) -> Result<Self> {
        if d.sectors() < 68 {
            return Err(Error::Size);
        }
        d.read(1, h)?;
        let size = u32_at(h, 12) as usize;
        let check = u32_at(h, 16);
        h[16..20].fill(0);
        if &h[..8] != b"EFI PART"
            || u32_at(h, 8) != 0x10000
            || !(92..=SECTOR).contains(&size)
            || crc32(&h[..size]) != check
            || u64_at(h, 24) != 1
            || u64_at(h, 32) != d.sectors() - 1
        {
            return Err(Error::Layout);
        }
        let first = u64_at(h, 40);
        let last = u64_at(h, 48);
        let location = u64_at(h, 72);
        let count = u32_at(h, 80) as usize;
        if !(1..=128).contains(&count)
            || u32_at(h, 84) != 128
            || location < 2
            || first > last
            || last > d.sectors() - 34
        {
            return Err(Error::Layout);
        }
        let bytes = count * 128;
        let sectors = bytes.div_ceil(SECTOR);
        if first < 34 || location > first - sectors as u64 {
            return Err(Error::Layout);
        }
        let mut data = [0; gpt::TABLE];
        d.read(location, &mut data[..sectors * SECTOR])?;
        if crc32(&data[..bytes]) != u32_at(h, 88) {
            return Err(Error::Layout);
        }
        let mut list = Self::default();
        for entry in data[..bytes].chunks_exact(128) {
            if entry[..16] != BASIC_DATA && entry[..16] != gpt::ESP_GUID {
                continue;
            }
            let start = u64_at(entry, 32);
            let end = u64_at(entry, 40);
            if start < first || start > end || end > last {
                return Err(Error::Layout);
            }
            list.add(d.sectors(), start, end - start + 1)?;
        }
        Ok(list)
    }
}
