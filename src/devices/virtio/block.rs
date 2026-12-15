use crate::storage::{transfer, CHUNK, SECTOR};

const SIZE_MAX: u32 = 1 << 1;
const SEG_MAX: u32 = 1 << 2;
const READ_ONLY: u32 = 1 << 5;
const BLOCK_SIZE: u32 = 1 << 6;
const FLUSH: u32 = 1 << 9;
pub const OPTIONS: u32 = SIZE_MAX | SEG_MAX | READ_ONLY | BLOCK_SIZE | FLUSH;
pub const HEADER: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Operation {
    Read = 0,
    Write = 1,
    Flush = 4,
}

pub struct Geometry {
    pub sectors: u64,
    pub limit: usize,
    pub read_only: bool,
}

impl Geometry {
    pub fn read(has: impl Fn(u32) -> bool, field: impl Fn(usize) -> Option<u32>) -> Option<Self> {
        let sectors = u64::from(field(0)?) | u64::from(field(4)?) << 32;
        if sectors == 0
            || sectors.checked_mul(SECTOR as u64).is_none()
            || (has(BLOCK_SIZE) && field(20)? != SECTOR as u32)
            || (has(SEG_MAX) && field(12)? == 0)
        {
            return None;
        }
        let mut limit = CHUNK;
        if has(SIZE_MAX) {
            let bytes = field(8)? as usize;
            limit = limit.min(bytes - bytes % SECTOR);
            if limit == 0 {
                return None;
            }
        }
        Some(Self {
            sectors,
            limit,
            read_only: has(READ_ONLY) || !has(FLUSH),
        })
    }

    pub fn request(&self, op: Operation, sector: u64, size: usize) -> Option<Request> {
        if self.read_only && op != Operation::Read {
            return None;
        }
        if op == Operation::Flush {
            if sector != 0 || size != 0 {
                return None;
            }
        } else {
            if size > self.limit {
                return None;
            }
            transfer(self.sectors, sector, size).ok()?;
        }
        let mut header = [0; HEADER];
        header[..4].copy_from_slice(&(op as u32).to_le_bytes());
        header[8..].copy_from_slice(&sector.to_le_bytes());
        let written = if op == Operation::Read { size + 1 } else { 1 };
        Some(Request { header, written })
    }
}

pub struct Request {
    pub header: [u8; HEADER],
    written: usize,
}

impl Request {
    pub fn accepted(&self, head: usize, bytes: usize, status: u8) -> bool {
        head == 0 && bytes == self.written && status == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Operation::*;

    fn disk(flags: u32, capacity: u64, size: u32, count: u32, block: u32) -> Option<Geometry> {
        Geometry::read(
            |feature| flags & feature != 0,
            |offset| {
                Some(match offset {
                    0 => capacity as u32,
                    4 => (capacity >> 32) as u32,
                    8 if flags & SIZE_MAX != 0 => size,
                    12 if flags & SEG_MAX != 0 => count,
                    20 if flags & BLOCK_SIZE != 0 => block,
                    _ => panic!("read of unsupported field"),
                })
            },
        )
    }

    #[test]
    fn checks_optional_fields_and_uses_sector_aligned_segments() {
        let flags = SIZE_MAX | SEG_MAX | BLOCK_SIZE | FLUSH;
        let d = disk(flags, 2048, 2050, 1, 512).unwrap();
        assert_eq!(d.limit, 2048);
        assert!(d.request(Read, 2044, 2048).is_some());
        assert!(d.request(Write, 2045, 2048).is_none());
        assert!(d.request(Read, 0, 2560).is_none());
        assert!(disk(flags, 1, 511, 1, 512).is_none());
        assert!(disk(flags, 1, 512, 0, 512).is_none());
        assert!(disk(flags, 1, 512, 1, 4096).is_none());
        assert!(disk(0, 0, 0, 0, 0).is_none());
        assert!(disk(0, u64::MAX, 0, 0, 0).is_none());
        assert_eq!(disk(FLUSH, 1, 0, 0, 0).unwrap().limit, CHUNK);
        assert!(Geometry::read(|_| false, |_| None).is_none());
    }

    #[test]
    fn restricts_read_only_disks_and_disks_without_flush() {
        for flags in [0, READ_ONLY, FLUSH | READ_ONLY] {
            let d = disk(flags, 4, 0, 0, 0).unwrap();
            assert!(d.read_only);
            assert!(d.request(Read, 0, 512).is_some());
            assert!(d.request(Write, 0, 512).is_none());
            assert!(d.request(Flush, 0, 0).is_none());
        }
    }

    #[test]
    fn checks_request_headers_and_the_entire_completion() {
        let sector = 0x11_2233_4455;
        let d = disk(FLUSH, sector + 1, 0, 0, 0).unwrap();
        let r = d.request(Read, sector, 512).unwrap();
        assert_eq!(
            r.header,
            [0, 0, 0, 0, 0, 0, 0, 0, 0x55, 0x44, 0x33, 0x22, 0x11, 0, 0, 0]
        );
        assert!(r.accepted(0, 513, 0));
        for (head, bytes, status) in [
            (1, 513, 0),
            (0, 512, 0),
            (0, 514, 0),
            (0, 513, 1),
            (0, 513, 2),
            (0, 513, 255),
        ] {
            assert!(!r.accepted(head, bytes, status));
        }
        assert!(d.request(Read, sector, 0).is_none());
        assert!(d.request(Write, sector, 511).is_none());
        assert!(d.request(Read, u64::MAX, 512).is_none());
        let w = d.request(Write, 0, 512).unwrap();
        assert_eq!(w.header[0], 1);
        assert!(w.accepted(0, 1, 0));
        assert!(!w.accepted(0, 513, 0));
        let f = d.request(Flush, 0, 0).unwrap();
        assert_eq!(f.header[0], 4);
        assert!(f.accepted(0, 1, 0));
        assert!(d.request(Flush, 1, 0).is_none());
        assert!(d.request(Flush, 0, 512).is_none());
    }
}
