use super::{
    fat32::write::FatWriter, gpt, Device, Error, Result, BIOS_BOOT_SECTORS, BIOS_BOOT_START,
    ESP_SECTORS, MIN_DUAL_DATA_SECTORS, MIN_SECTORS, SECTOR,
};
use crate::checksum::crc32;

const ALIGN: u64 = 2048; // 1 MiB partition alignment
const MBR_STAGE2_GAP_LBA: u64 = 64; // Clear of legacy CHS track 1..63, inside 1 MiB post-MBR gap
pub const MBR_LUMEN_DATA_TYPE: u8 = 0x4c;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallMode {
    BlankStandalone,
    DualBootGpt {
        existing_partitions: u8,
        esp_lba: Option<u64>,
        esp_sectors: u64,
        esp_hosts_kernel: bool,
        boot_lba: u64,
        data_lba: u64,
        data_sectors: u64,
        bios_stage2_lba: Option<u64>,
    },
    DualBootMbr {
        existing_partitions: u8,
        boot_lba: u64,
        boot_sectors: u64,
        data_lba: u64,
        data_sectors: u64,
        bios_stage2_lba: u64,
        stage2_in_boot_reserved: bool,
    },
}

impl InstallMode {
    pub fn free_mib(self, total_sectors: u64) -> u64 {
        match self {
            Self::BlankStandalone => total_sectors / 2048,
            Self::DualBootGpt {
                esp_hosts_kernel,
                data_sectors,
                ..
            } => {
                let extra = if esp_hosts_kernel { 0 } else { ESP_SECTORS };
                (data_sectors + extra) / 2048
            }
            Self::DualBootMbr {
                boot_sectors,
                data_sectors,
                ..
            } => (boot_sectors + data_sectors) / 2048,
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

fn occupied(data: &[u8]) -> bool {
    let (words, tail) = data.as_chunks::<8>();
    words.iter().any(|w| u64::from_ne_bytes(*w) != 0) || tail.iter().any(|&v| v != 0)
}

fn looks_like_filesystem(sector: &[u8; SECTOR]) -> bool {
    &sector[3..11] == b"NTFS    "
        || &sector[3..11] == b"EXFAT   "
        || &sector[82..90] == b"FAT32   "
        || &sector[..8] == b"EFI PART"
        || &sector[..8] == b"LUMENV01"
}

fn find_largest_gap(
    used: &[(u64, u64)], // inclusive [start, end]
    min_lba: u64,
    max_lba_inclusive: u64,
) -> Option<(u64, u64)> {
    let mut intervals = [(0u64, 0u64); 128];
    let n = used.len().min(intervals.len());
    intervals[..n].copy_from_slice(&used[..n]);
    // Simple insertion sort by start LBA
    for i in 1..n {
        let key = intervals[i];
        let mut j = i;
        while j > 0 && intervals[j - 1].0 > key.0 {
            intervals[j] = intervals[j - 1];
            j -= 1;
        }
        intervals[j] = key;
    }

    let mut best: Option<(u64, u64)> = None;
    let mut cursor = min_lba.next_multiple_of(ALIGN);

    for &(s, e) in &intervals[..n] {
        if s > cursor {
            let gap_end = s - 1;
            if gap_end >= cursor {
                let len = gap_end - cursor + 1;
                if best.is_none_or(|(_, bl)| len > bl) {
                    best = Some((cursor, len));
                }
            }
        }
        let next = e.saturating_add(1).next_multiple_of(ALIGN);
        if next > cursor {
            cursor = next;
        }
    }
    if cursor <= max_lba_inclusive {
        let len = max_lba_inclusive - cursor + 1;
        if best.is_none_or(|(_, bl)| len > bl) {
            best = Some((cursor, len));
        }
    }
    best
}

pub fn inspect(d: &mut impl Device, kernel_bytes: usize) -> Result<InstallMode> {
    if d.read_only() {
        return Err(Error::Unsupported);
    }
    let total = d.sectors();
    if total < MIN_SECTORS {
        return Err(Error::Size);
    }
    let mut edges = [0u8; 34 * SECTOR];
    let mut edges_empty = true;
    for start in [0, total - 34] {
        d.read(start, &mut edges)?;
        if occupied(&edges) {
            edges_empty = false;
            break;
        }
    }
    if edges_empty {
        return Ok(InstallMode::BlankStandalone);
    }

    // Not blank at edges -> inspect MBR / GPT strictly for safe non-destructive dual boot.
    let mut mbr = [0u8; SECTOR];
    d.read(0, &mut mbr)?;
    if mbr[510] != 0x55 || mbr[511] != 0xaa {
        return Err(Error::Occupied);
    }
    let is_gpt = mbr[446..510].chunks_exact(16).any(|e| e[4] == 0xee);
    if is_gpt {
        inspect_gpt(d, total, kernel_bytes)
    } else {
        inspect_mbr(d, total, &mbr)
    }
}

fn inspect_gpt(d: &mut impl Device, total: u64, kernel_bytes: usize) -> Result<InstallMode> {
    let mut hdr = [0u8; SECTOR];
    d.read(1, &mut hdr)?;
    let hdr_size = u32_le(&hdr, 12) as usize;
    let saved_crc = u32_le(&hdr, 16);
    let mut check = hdr;
    check[16..20].fill(0);
    if &hdr[..8] != b"EFI PART"
        || u32_le(&hdr, 8) != 0x10000
        || !(92..=SECTOR).contains(&hdr_size)
        || crc32(&check[..hdr_size]) != saved_crc
        || u64_le(&hdr, 24) != 1
        || u64_le(&hdr, 32) != total - 1
    {
        return Err(Error::Occupied);
    }
    let first_usable = u64_le(&hdr, 40);
    let last_usable = u64_le(&hdr, 48);
    let table_lba = u64_le(&hdr, 72);
    let count = u32_le(&hdr, 80) as usize;
    if !(1..=128).contains(&count)
        || u32_le(&hdr, 84) != 128
        || table_lba != 2
        || first_usable < 34
        || first_usable > last_usable
        || last_usable > total - 34
    {
        return Err(Error::Occupied);
    }
    let mut table = [0u8; gpt::TABLE];
    let bytes = count * 128;
    d.read(table_lba, &mut table[..bytes.next_multiple_of(SECTOR)])?;
    if crc32(&table[..bytes]) != u32_le(&hdr, 88) {
        return Err(Error::Occupied);
    }

    let mut used = [(0u64, 0u64); 128];
    let mut used_count = 0usize;
    let mut free_slots = 0usize;
    let mut existing_esp: Option<(u64, u64)> = None;
    let mut bios_gap_used = false;

    for e in table[..bytes].chunks_exact(128) {
        if e[..16].iter().all(|&b| b == 0) {
            free_slots += 1;
            continue;
        }
        if e[..16] == gpt::LUMEN_GUID {
            return Err(Error::Occupied);
        }
        let s = u64_le(e, 32);
        let l = u64_le(e, 40);
        if s < first_usable || l < s || l > last_usable {
            return Err(Error::Occupied);
        }
        if s < BIOS_BOOT_START + BIOS_BOOT_SECTORS && l >= BIOS_BOOT_START {
            bios_gap_used = true;
        }
        if e[..16] == gpt::ESP_GUID && existing_esp.is_none() {
            existing_esp = Some((s, l - s + 1));
        }
        used[used_count] = (s, l);
        used_count += 1;
    }

    if used_count == 0 {
        return Err(Error::Occupied);
    }

    let mut esp_hosts_kernel = false;
    let mut esp_lba = None;
    let mut esp_sectors = 0;
    if let Some((elba, esec)) = existing_esp {
        if let Ok(fat) = FatWriter::mount(d, elba, esec) {
            if let Ok(free) = fat.free_bytes(d) {
                if free >= 512 * 1024 {
                    esp_lba = Some(elba);
                    esp_sectors = esec;
                    let needed_with_kernel = (kernel_bytes as u64).saturating_add(4 * 1024 * 1024);
                    if free >= needed_with_kernel {
                        esp_hosts_kernel = true;
                    }
                }
            }
        }
    }

    let bios_stage2_lba =
        (!bios_gap_used && first_usable <= BIOS_BOOT_START).then_some(BIOS_BOOT_START);
    let slots_needed =
        if esp_hosts_kernel { 1 } else { 2 } + usize::from(bios_stage2_lba.is_some());
    if free_slots < slots_needed {
        return Err(Error::Size);
    }

    let min_gap = if esp_hosts_kernel {
        MIN_DUAL_DATA_SECTORS
    } else {
        ESP_SECTORS + MIN_DUAL_DATA_SECTORS
    };
    let (gap_start, gap_len) =
        find_largest_gap(&used[..used_count], first_usable.max(ALIGN), last_usable)
            .ok_or(Error::Size)?;
    if gap_len < min_gap {
        return Err(Error::Size);
    }

    // Extra safety check: make sure start of unallocated gap isn't an unlisted active filesystem.
    let mut probe = [0u8; SECTOR];
    d.read(gap_start, &mut probe)?;
    if looks_like_filesystem(&probe) {
        return Err(Error::Occupied);
    }

    let (boot_lba, data_lba, data_sectors) = if esp_hosts_kernel {
        (esp_lba.ok_or(Error::Layout)?, gap_start, gap_len)
    } else {
        (gap_start, gap_start + ESP_SECTORS, gap_len - ESP_SECTORS)
    };

    Ok(InstallMode::DualBootGpt {
        existing_partitions: used_count.min(255) as u8,
        esp_lba,
        esp_sectors,
        esp_hosts_kernel,
        boot_lba,
        data_lba,
        data_sectors,
        bios_stage2_lba,
    })
}

fn inspect_mbr(d: &mut impl Device, total: u64, mbr: &[u8; SECTOR]) -> Result<InstallMode> {
    if total > u64::from(u32::MAX) {
        return Err(Error::Unsupported);
    }
    let mut used = [(0u64, 0u64); 4];
    let mut used_count = 0usize;
    let mut free_slots = 0usize;

    for raw in mbr[446..510].chunks_exact(16) {
        let ptype = raw[4];
        if ptype == 0 {
            if raw.iter().any(|&b| b != 0) {
                return Err(Error::Occupied);
            }
            free_slots += 1;
            continue;
        }
        if !matches!(raw[0], 0 | 0x80) || ptype == MBR_LUMEN_DATA_TYPE {
            return Err(Error::Occupied);
        }
        let start = u64::from(u32_le(raw, 8));
        let len = u64::from(u32_le(raw, 12));
        if start == 0 || len == 0 || start.checked_add(len).is_none_or(|e| e > total) {
            return Err(Error::Occupied);
        }
        let end = start + len - 1;
        // Reject overlapping existing MBR entries
        if used[..used_count]
            .iter()
            .any(|&(s, e)| s <= end && start <= e)
        {
            return Err(Error::Occupied);
        }
        used[used_count] = (start, end);
        used_count += 1;
    }

    if used_count == 0 {
        return Err(Error::Occupied);
    }
    if free_slots < 2 {
        return Err(Error::Size);
    }

    let min_gap = ESP_SECTORS + MIN_DUAL_DATA_SECTORS;
    let (gap_start, gap_len) =
        find_largest_gap(&used[..used_count], ALIGN, total - 1).ok_or(Error::Size)?;
    if gap_len < min_gap {
        return Err(Error::Size);
    }

    let mut probe = [0u8; SECTOR];
    d.read(gap_start, &mut probe)?;
    if looks_like_filesystem(&probe) {
        return Err(Error::Occupied);
    }

    // Prefer post-MBR gap (LBA 64..575) ONLY if completely outside all partitions and zeroed;
    // otherwise store Stage 2 safely inside Lumen Boot partition's reserved FAT32 sectors!
    let gap_overlaps = used[..used_count]
        .iter()
        .any(|&(s, e)| s < MBR_STAGE2_GAP_LBA + BIOS_BOOT_SECTORS && e >= MBR_STAGE2_GAP_LBA);
    let mut gap_empty = !gap_overlaps;
    if gap_empty {
        let mut buf = [0u8; 32 * SECTOR];
        let mut lba = MBR_STAGE2_GAP_LBA;
        while lba < MBR_STAGE2_GAP_LBA + BIOS_BOOT_SECTORS {
            d.read(lba, &mut buf)?;
            if occupied(&buf) {
                gap_empty = false;
                break;
            }
            lba += 32;
        }
    }

    let (bios_stage2_lba, stage2_in_boot_reserved) = if gap_empty {
        (MBR_STAGE2_GAP_LBA, false)
    } else {
        (gap_start + 32, true)
    };

    Ok(InstallMode::DualBootMbr {
        existing_partitions: used_count as u8,
        boot_lba: gap_start,
        boot_sectors: ESP_SECTORS,
        data_lba: gap_start + ESP_SECTORS,
        data_sectors: gap_len - ESP_SECTORS,
        bios_stage2_lba,
        stage2_in_boot_reserved,
    })
}

pub fn mbr_chs(lba: u64) -> [u8; 3] {
    if lba >= 1023 * 255 * 63 {
        return [0xfe, 0xff, 0xff];
    }
    let cyl = (lba / (255 * 63)) as u16;
    let rem = lba % (255 * 63);
    let head = (rem / 63) as u8;
    let sec = ((rem % 63) + 1) as u8;
    [
        head,
        (sec & 0x3f) | (((cyl >> 8) as u8) << 6),
        (cyl & 0xff) as u8,
    ]
}
