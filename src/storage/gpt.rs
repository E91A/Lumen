use super::{put16, put32, put64, Id, DATA, ESP, ESP_SECTORS, MIN_SECTORS, SECTOR};
use crate::checksum::crc32;

pub(super) const ESP_GUID: Id = [
    0x28, 0x73, 0x2a, 0xc1, 0x1f, 0xf8, 0xd2, 0x11, 0xba, 0x4b, 0x00, 0xa0, 0xc9, 0x3e, 0xc9, 0x3b,
];
const LUMEN_GUID: Id = [
    0x25, 0xf3, 0x1f, 0x9b, 0xdc, 0x39, 0x8e, 0x4b, 0x9f, 0x54, 0x31, 0xb6, 0xc4, 0x4f, 0xbf, 0x68,
];
pub const TABLE: usize = 128 * 128;

pub struct Headers {
    pub mbr: [u8; SECTOR],
    pub primary: [u8; SECTOR],
    pub backup: [u8; SECTOR],
    pub table: [u8; TABLE],
}

fn entry(out: &mut [u8], kind: Id, mut disk: Id, tag: u8, first: u64, last: u64, name: &str) {
    disk[15] ^= tag;
    out[..16].copy_from_slice(&kind);
    out[16..32].copy_from_slice(&disk);
    put64(out, 32, first);
    put64(out, 40, last);
    for (i, c) in name.encode_utf16().take(36).enumerate() {
        put16(out, 56 + 2 * i, c);
    }
}

impl Headers {
    pub fn new(total: u64, disk: Id) -> Self {
        assert!(total >= MIN_SECTORS);
        let mut mbr = [0; SECTOR];
        mbr[447..450].copy_from_slice(&[0, 2, 0]);
        mbr[450] = 0xee;
        mbr[451..454].fill(0xff);
        put32(&mut mbr, 454, 1);
        put32(&mut mbr, 458, (total - 1).min(u32::MAX as u64) as u32);
        put16(&mut mbr, 510, 0xaa55);
        let mut table = [0; TABLE];
        entry(
            &mut table[..128],
            ESP_GUID,
            disk,
            1,
            ESP,
            ESP + ESP_SECTORS - 1,
            "Lumen System",
        );
        entry(
            &mut table[128..256],
            LUMEN_GUID,
            disk,
            2,
            DATA,
            total - 34,
            "Lumen Data",
        );
        let sum = crc32(&table);
        let header = |this, other, entries| {
            let mut h = [0; SECTOR];
            h[..8].copy_from_slice(b"EFI PART");
            put32(&mut h, 8, 0x10000);
            put32(&mut h, 12, 92);
            put64(&mut h, 24, this);
            put64(&mut h, 32, other);
            put64(&mut h, 40, 34);
            put64(&mut h, 48, total - 34);
            h[56..72].copy_from_slice(&disk);
            put64(&mut h, 72, entries);
            put32(&mut h, 80, 128);
            put32(&mut h, 84, 128);
            put32(&mut h, 88, sum);
            let crc = crc32(&h[..92]);
            put32(&mut h, 16, crc);
            h
        };
        Self {
            mbr,
            primary: header(1, total - 1, 2),
            backup: header(total - 1, 1, total - 33),
            table,
        }
    }
}
