use super::install::write_checked;
use super::{put16, put32, Device, Record, Result, CHUNK, ESP, ESP_SECTORS, SECTOR};

const RESERVED: u64 = 32;
const FAT_SECTORS: u64 = 1024;
const BASE: u64 = ESP + RESERVED + 2 * FAT_SECTORS;
const CLUSTERS: u64 = ESP_SECTORS - RESERVED - 2 * FAT_SECTORS;
const EOC: u32 = 0x0fff_ffff;
const ROOT: u32 = 2;
const EFI: u32 = 3;
const BOOT: u32 = 4;
const CFG: u32 = 5;
const FIRST: u32 = 6;
pub const RECORD: u64 = BASE + (CFG - ROOT) as u64;
pub const PAYLOAD: u64 = BASE + (FIRST - ROOT) as u64;
const _: () = assert!(CLUSTERS >= 65525 && CLUSTERS + 2 <= FAT_SECTORS * 128);

fn boot_sector(record: &Record) -> [u8; SECTOR] {
    let mut b = [0; SECTOR];
    b[..11].copy_from_slice(b"\xeb\x58\x90LUMEN   ");
    put16(&mut b, 11, SECTOR as u16);
    b[13] = 1;
    put16(&mut b, 14, RESERVED as u16);
    b[16] = 2;
    b[21] = 0xf8;
    put16(&mut b, 24, 63);
    put16(&mut b, 26, 255);
    put32(&mut b, 28, ESP as u32);
    put32(&mut b, 32, ESP_SECTORS as u32);
    put32(&mut b, 36, FAT_SECTORS as u32);
    put32(&mut b, 44, ROOT);
    put16(&mut b, 48, 1);
    put16(&mut b, 50, 6);
    b[64] = 0x80;
    b[66] = 0x29;
    b[67..71].copy_from_slice(&record.disk[..4]);
    b[71..90].copy_from_slice(b"LUMEN      FAT32   ");
    put16(&mut b, 510, 0xaa55);
    b
}

fn info(next: u32) -> [u8; SECTOR] {
    let mut b = [0; SECTOR];
    put32(&mut b, 0, 0x4161_5252);
    put32(&mut b, 484, 0x6141_7272);
    put32(&mut b, 488, CLUSTERS as u32 - (next - ROOT));
    put32(&mut b, 492, next);
    put32(&mut b, 508, 0xaa55_0000);
    b
}

fn leaf(dir: &mut [u8], i: usize, name: &[u8; 11], attrs: u8, cluster: u32, len: usize) {
    let out = &mut dir[i * 32..i * 32 + 32];
    out[..11].copy_from_slice(name);
    out[11] = attrs;
    let date = ((2026 - 1980) << 9) | (1 << 5) | 1;
    for offset in [16, 18, 24] {
        put16(out, offset, date);
    }
    put16(out, 20, (cluster >> 16) as u16);
    put16(out, 26, cluster as u16);
    put32(out, 28, len as u32);
}

pub fn format(d: &mut impl Device, record: &Record, check: &mut [u8; CHUNK]) -> Result<()> {
    let next = FIRST + record.bytes.div_ceil(SECTOR) as u32;
    let mut scratch = [0; CHUNK];
    let dirs = &mut scratch[..SECTOR * 3];
    leaf(dirs, 0, b"LUMEN      ", 8, 0, 0);
    leaf(dirs, 1, b"EFI        ", 16, EFI, 0);
    leaf(dirs, 2, b"LUMEN   CFG", 0x20, CFG, SECTOR);
    for (number, cluster, parent) in [(1, EFI, 0), (2, BOOT, EFI)] {
        let dir = &mut dirs[number * SECTOR..];
        leaf(dir, 0, b".          ", 16, cluster, 0);
        leaf(dir, 1, b"..         ", 16, parent, 0);
        if number == 1 {
            leaf(dir, 2, b"BOOT       ", 16, BOOT, 0);
        } else {
            leaf(dir, 2, b"BOOTX64 EFI", 0x20, FIRST, record.bytes);
        }
    }
    write_checked(d, BASE, dirs, check)?;
    write_checked(d, RECORD, &record.encode(), check)?;
    for first in (0..next).step_by(CHUNK / 4) {
        scratch.fill(0);
        let entries = (next - first).min(CHUNK as u32 / 4);
        for n in 0..entries {
            let cluster = first + n;
            let value = match cluster {
                0 => 0x0fff_fff8,
                n if n < FIRST || n + 1 == next => EOC,
                n => n + 1,
            };
            put32(&mut scratch, n as usize * 4, value);
        }
        let length = (entries as usize * 4).next_multiple_of(SECTOR);
        for copy in 0..2 {
            let start = ESP + RESERVED + copy * FAT_SECTORS + u64::from(first) / 128;
            write_checked(d, start, &scratch[..length], check)?;
        }
    }
    for offset in [6, 0] {
        write_checked(d, ESP + offset + 1, &info(next), check)?;
        write_checked(d, ESP + offset, &boot_sector(record), check)?;
    }
    Ok(())
}
