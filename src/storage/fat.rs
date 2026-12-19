use super::install::write_checked;
use super::{put16, put32, Device, Record, Result, CHUNK, ESP, ESP_SECTORS, SECTOR};

pub const DEFAULT_RESERVED: u64 = 32;
pub const STAGE2_RESERVED: u64 = 32 + 512; // Holds 256 KiB BIOS Stage 2 inside reserved sectors
const FAT_SECTORS: u64 = 1024;
const BASE: u64 = ESP + DEFAULT_RESERVED + 2 * FAT_SECTORS;
const EOC: u32 = 0x0fff_ffff;
const ROOT: u32 = 2;
const EFI: u32 = 3;
const BOOT: u32 = 4;
const CFG: u32 = 5;
const FIRST: u32 = 6;

pub const RECORD: u64 = BASE + (CFG - ROOT) as u64;
pub const PAYLOAD: u64 = BASE + (FIRST - ROOT) as u64;

const _: () = assert!(
    ESP_SECTORS - STAGE2_RESERVED - 2 * FAT_SECTORS >= 65525
        && (ESP_SECTORS - DEFAULT_RESERVED - 2 * FAT_SECTORS) + 2 <= FAT_SECTORS * 128
);

pub const fn data_base(part_lba: u64, reserved: u64) -> u64 {
    part_lba + reserved + 2 * FAT_SECTORS
}

pub const fn payload_lba(part_lba: u64, reserved: u64) -> u64 {
    data_base(part_lba, reserved) + (FIRST - ROOT) as u64
}

pub const fn record_lba(part_lba: u64, reserved: u64) -> u64 {
    data_base(part_lba, reserved) + (CFG - ROOT) as u64
}

fn boot_sector(part_lba: u64, reserved: u64, record: &Record) -> [u8; SECTOR] {
    let mut b = [0; SECTOR];
    b[..11].copy_from_slice(b"\xeb\x58\x90LUMEN   ");
    put16(&mut b, 11, SECTOR as u16);
    b[13] = 1;
    put16(&mut b, 14, reserved as u16);
    b[16] = 2;
    b[21] = 0xf8;
    put16(&mut b, 24, 63);
    put16(&mut b, 26, 255);
    put32(&mut b, 28, part_lba as u32);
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

fn info(reserved: u64, next: u32) -> [u8; SECTOR] {
    let clusters = ESP_SECTORS - reserved - 2 * FAT_SECTORS;
    let mut b = [0; SECTOR];
    put32(&mut b, 0, 0x4161_5252);
    put32(&mut b, 484, 0x6141_7272);
    put32(&mut b, 488, clusters as u32 - (next - ROOT));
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

/// Formats a 64 MiB FAT32 Lumen System Partition starting at `part_lba` with `reserved` sectors.
/// Expects the kernel payload (`record.bytes`) to already be written at `payload_lba(part_lba, reserved)`.
/// If `uefi_boot` is non-empty, writes the UEFI Boot Manager at `\EFI\BOOT\BOOTX64.EFI` and
/// `\EFI\LUMEN\BOOTX64.EFI`, and links `\EFI\LUMEN\LUMEN.EFI` to the kernel at cluster `FIRST`.
pub fn format_at(
    d: &mut impl Device,
    part_lba: u64,
    reserved: u64,
    record: &Record,
    uefi_boot: &[u8],
    check: &mut [u8; CHUNK],
) -> Result<()> {
    let base = data_base(part_lba, reserved);
    let kernel_clusters = record.bytes.div_ceil(SECTOR) as u32;
    let lumen_dir = FIRST + kernel_clusters;
    let has_bootmgr = !uefi_boot.is_empty();
    let bootmgr_first = lumen_dir + 1;
    let bootmgr_clusters = if has_bootmgr {
        uefi_boot.len().div_ceil(SECTOR) as u32
    } else {
        0
    };
    let next = bootmgr_first + bootmgr_clusters;

    let (bootx64_cluster, bootx64_len) = if has_bootmgr {
        (bootmgr_first, uefi_boot.len())
    } else {
        (FIRST, record.bytes)
    };

    // Write \EFI\LUMEN directory cluster + UEFI Boot Manager payload clusters right after kernel.
    let mut lumen_sec = [0u8; SECTOR];
    leaf(&mut lumen_sec, 0, b".          ", 16, lumen_dir, 0);
    leaf(&mut lumen_sec, 1, b"..         ", 16, EFI, 0);
    leaf(&mut lumen_sec, 2, b"LUMEN   EFI", 0x20, FIRST, record.bytes);
    leaf(&mut lumen_sec, 3, b"LUMEN   CFG", 0x20, CFG, SECTOR);
    if has_bootmgr {
        leaf(
            &mut lumen_sec,
            4,
            b"BOOTX64 EFI",
            0x20,
            bootmgr_first,
            uefi_boot.len(),
        );
    }
    write_checked(d, base + u64::from(lumen_dir - ROOT), &lumen_sec, check)?;

    if has_bootmgr {
        let start_lba = base + u64::from(bootmgr_first - ROOT);
        for (i, piece) in uefi_boot.chunks(CHUNK).enumerate() {
            let pos = i * CHUNK;
            let lba = start_lba + (pos / SECTOR) as u64;
            if piece.len().is_multiple_of(SECTOR) {
                write_checked(d, lba, piece, check)?;
            } else {
                let len = piece.len().next_multiple_of(SECTOR);
                let mut padded = [0u8; CHUNK];
                padded[..piece.len()].copy_from_slice(piece);
                write_checked(d, lba, &padded[..len], check)?;
            }
        }
    }

    // Write ROOT (cluster 2), \EFI (cluster 3), \EFI\BOOT (cluster 4), and \LUMEN.CFG (cluster 5).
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
            leaf(dir, 3, b"LUMEN      ", 16, lumen_dir, 0);
        } else {
            leaf(dir, 2, b"BOOTX64 EFI", 0x20, bootx64_cluster, bootx64_len);
        }
    }
    write_checked(d, base, dirs, check)?;
    write_checked(d, record_lba(part_lba, reserved), &record.encode(), check)?;

    // Write both FAT tables.
    let kernel_last = FIRST + kernel_clusters - 1;
    let bootmgr_last = if has_bootmgr {
        bootmgr_first + bootmgr_clusters - 1
    } else {
        0
    };
    for first in (0..next).step_by(CHUNK / 4) {
        scratch.fill(0);
        let entries = (next - first).min(CHUNK as u32 / 4);
        for n in 0..entries {
            let cluster = first + n;
            let value = match cluster {
                0 => 0x0fff_fff8,
                1..=5 => EOC,
                c if c == kernel_last => EOC,
                c if c == lumen_dir => EOC,
                c if has_bootmgr && c == bootmgr_last => EOC,
                c => c + 1,
            };
            put32(&mut scratch, n as usize * 4, value);
        }
        let length = (entries as usize * 4).next_multiple_of(SECTOR);
        for copy in 0..2 {
            let start = part_lba + reserved + copy * FAT_SECTORS + u64::from(first) / 128;
            write_checked(d, start, &scratch[..length], check)?;
        }
    }
    for offset in [6, 0] {
        write_checked(d, part_lba + offset + 1, &info(reserved, next), check)?;
        write_checked(
            d,
            part_lba + offset,
            &boot_sector(part_lba, reserved, record),
            check,
        )?;
    }
    Ok(())
}
