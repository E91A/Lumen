use super::{
    install::write_checked, put16, put32, put64, Device, Error, Id, Result, BIOS_BOOT_SECTORS,
    BIOS_BOOT_START, CHUNK, DATA, ESP, ESP_SECTORS, MIN_SECTORS, SECTOR,
};
use crate::checksum::crc32;

pub(super) const ESP_GUID: Id = [
    0x28, 0x73, 0x2a, 0xc1, 0x1f, 0xf8, 0xd2, 0x11, 0xba, 0x4b, 0x00, 0xa0, 0xc9, 0x3e, 0xc9, 0x3b,
];
pub(super) const LUMEN_GUID: Id = [
    0x25, 0xf3, 0x1f, 0x9b, 0xdc, 0x39, 0x8e, 0x4b, 0x9f, 0x54, 0x31, 0xb6, 0xc4, 0x4f, 0xbf, 0x68,
];
pub(super) const BIOS_BOOT_GUID: Id = [
    0x48, 0x61, 0x68, 0x21, 0x49, 0x64, 0x6f, 0x6e, 0x74, 0x4e, 0x65, 0x65, 0x64, 0x45, 0x46, 0x49,
];
pub const TABLE: usize = 128 * 128;

pub struct Headers {
    pub mbr: [u8; SECTOR],
    pub primary: [u8; SECTOR],
    pub backup: [u8; SECTOR],
    pub table: [u8; TABLE],
}

#[derive(Clone, Copy)]
pub struct NewPartition<'a> {
    pub kind: Id,
    pub tag: u8,
    pub first: u64,
    pub last: u64,
    pub name: &'a str,
}

fn entry(out: &mut [u8], kind: Id, mut disk: Id, tag: u8, first: u64, last: u64, name: &str) {
    out.fill(0);
    disk[15] ^= tag;
    out[..16].copy_from_slice(&kind);
    out[16..32].copy_from_slice(&disk);
    put64(out, 32, first);
    put64(out, 40, last);
    for (i, c) in name.encode_utf16().take(36).enumerate() {
        put16(out, 56 + 2 * i, c);
    }
}

fn make_header(
    total: u64,
    disk: Id,
    this: u64,
    other: u64,
    entries: u64,
    sum: u32,
) -> [u8; SECTOR] {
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
        entry(
            &mut table[256..384],
            BIOS_BOOT_GUID,
            disk,
            3,
            BIOS_BOOT_START,
            BIOS_BOOT_START + BIOS_BOOT_SECTORS - 1,
            "Lumen BIOS Boot",
        );
        let sum = crc32(&table);
        Self {
            mbr,
            primary: make_header(total, disk, 1, total - 1, 2, sum),
            backup: make_header(total, disk, total - 1, 1, total - 33, sum),
            table,
        }
    }
}

fn u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn u64_le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o],
        b[o + 1],
        b[o + 2],
        b[o + 3],
        b[o + 4],
        b[o + 5],
        b[o + 6],
        b[o + 7],
    ])
}

/// Non-destructively appends new GPT partition entries while keeping all existing entries verbatim.
pub(super) fn append_partitions(
    d: &mut impl Device,
    disk_id: Id,
    additions: &[NewPartition<'_>],
    scratch: &mut [u8; CHUNK],
) -> Result<()> {
    let total = d.sectors();
    let mut primary = [0u8; SECTOR];
    d.read(1, &mut primary)?;
    let hdr_size = u32_le(&primary, 12) as usize;
    if &primary[..8] != b"EFI PART" || !(92..=SECTOR).contains(&hdr_size) {
        return Err(Error::Layout);
    }
    let saved_crc = u32_le(&primary, 16);
    let mut check = primary;
    check[16..20].fill(0);
    if crc32(&check[..hdr_size]) != saved_crc {
        return Err(Error::Layout);
    }
    let count = u32_le(&primary, 80) as usize;
    let table_lba = u64_le(&primary, 72);
    if !(1..=128).contains(&count) || u32_le(&primary, 84) != 128 || table_lba != 2 {
        return Err(Error::Layout);
    }
    let bytes = count * 128;
    let table_sectors = bytes.div_ceil(SECTOR);
    let mut table = [0u8; TABLE];
    d.read(table_lba, &mut table[..table_sectors * SECTOR])?;
    if crc32(&table[..bytes]) != u32_le(&primary, 88) {
        return Err(Error::Layout);
    }

    for add in additions {
        let mut placed = false;
        for slot in table[..bytes].chunks_exact_mut(128) {
            if slot[..16].iter().all(|&b| b == 0) {
                entry(
                    slot, add.kind, disk_id, add.tag, add.first, add.last, add.name,
                );
                placed = true;
                break;
            }
        }
        if !placed {
            return Err(Error::Size);
        }
    }

    let new_table_crc = crc32(&table[..bytes]);
    put32(&mut primary, 88, new_table_crc);
    put32(&mut primary, 16, 0);
    let primary_crc = crc32(&primary[..hdr_size]);
    put32(&mut primary, 16, primary_crc);

    let backup_entries_lba = total - 1 - table_sectors as u64;
    let mut backup = primary;
    put64(&mut backup, 24, total - 1);
    put64(&mut backup, 32, 1);
    put64(&mut backup, 72, backup_entries_lba);
    put32(&mut backup, 16, 0);
    let backup_crc = crc32(&backup[..hdr_size]);
    put32(&mut backup, 16, backup_crc);

    write_checked(
        d,
        backup_entries_lba,
        &table[..table_sectors * SECTOR],
        scratch,
    )?;
    write_checked(d, total - 1, &backup, scratch)?;
    d.flush()?;
    write_checked(d, table_lba, &table[..table_sectors * SECTOR], scratch)?;
    write_checked(d, 1, &primary, scratch)?;
    d.flush()?;
    Ok(())
}

/// Verifies a GPT disk's primary & backup headers and checks for a `LUMEN_GUID` data partition.
pub(super) fn verify_dual(d: &mut impl Device, data_lba: u64, data_sectors: u64) -> Result<()> {
    let total = d.sectors();
    let mut primary = [0u8; SECTOR];
    let mut backup = [0u8; SECTOR];
    d.read(1, &mut primary)?;
    d.read(total - 1, &mut backup)?;
    let hdr_size = u32_le(&primary, 12) as usize;
    if &primary[..8] != b"EFI PART"
        || &backup[..8] != b"EFI PART"
        || !(92..=SECTOR).contains(&hdr_size)
        || u32_le(&backup, 12) as usize != hdr_size
    {
        return Err(Error::Layout);
    }
    for (h, expected_self, expected_alt) in
        [(&primary, 1u64, total - 1), (&backup, total - 1, 1u64)]
    {
        let saved = u32_le(h, 16);
        let mut copy = *h;
        copy[16..20].fill(0);
        if crc32(&copy[..hdr_size]) != saved
            || u64_le(h, 24) != expected_self
            || u64_le(h, 32) != expected_alt
        {
            return Err(Error::Layout);
        }
    }
    let count = u32_le(&primary, 80) as usize;
    let table_lba = u64_le(&primary, 72);
    let backup_table_lba = u64_le(&backup, 72);
    if !(1..=128).contains(&count)
        || u32_le(&primary, 84) != 128
        || u32_le(&primary, 88) != u32_le(&backup, 88)
    {
        return Err(Error::Layout);
    }
    let bytes = count * 128;
    let sectors = bytes.div_ceil(SECTOR);
    let mut table = [0u8; TABLE];
    let mut btable = [0u8; TABLE];
    d.read(table_lba, &mut table[..sectors * SECTOR])?;
    d.read(backup_table_lba, &mut btable[..sectors * SECTOR])?;
    if table[..bytes] != btable[..bytes] || crc32(&table[..bytes]) != u32_le(&primary, 88) {
        return Err(Error::Layout);
    }

    let expected_end = data_lba
        .checked_add(data_sectors)
        .ok_or(Error::Layout)?
        .checked_sub(1)
        .ok_or(Error::Layout)?;
    let found = table[..bytes].chunks_exact(128).any(|e| {
        e[..16] == LUMEN_GUID && u64_le(e, 32) == data_lba && u64_le(e, 40) == expected_end
    });
    if !found {
        return Err(Error::Layout);
    }
    Ok(())
}
