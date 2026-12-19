use super::{
    fat,
    fat32::write::FatWriter,
    gpt::{self, Headers, NewPartition},
    plan::{self, InstallMode, MBR_LUMEN_DATA_TYPE},
    put32, BootKind, Device, DiskLayout, Error, Id, Record, Result, BIOS_BOOT_SECTORS,
    BIOS_BOOT_START, CHUNK, ESP, ESP_SECTORS, MIN_SECTORS, SECTOR,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Checking(u8),
    Copying(u8),
    Verifying,
}

#[derive(Clone, Copy)]
pub struct BootPayloads<'a> {
    pub mbr: &'a [u8],
    pub stage2: &'a [u8],
    pub uefi_boot: &'a [u8],
    pub kernel: &'a [u8],
}

fn occupied(data: &[u8]) -> bool {
    let (words, tail) = data.as_chunks::<8>();
    words.iter().any(|w| u64::from_ne_bytes(*w) != 0) || tail.iter().any(|&v| v != 0)
}

pub fn patch_mbr(
    mbr_code: &[u8],
    stage2_lba: u64,
    stage2_sectors: u16,
    out_sector: &mut [u8; SECTOR],
) -> Result<()> {
    if mbr_code.len() != 440 || &mbr_code[426..428] != b"LB" || &mbr_code[438..440] != b"LM" {
        return Err(Error::Verification);
    }
    out_sector[..440].copy_from_slice(mbr_code);
    out_sector[428..436].copy_from_slice(&stage2_lba.to_le_bytes());
    out_sector[436..438].copy_from_slice(&stage2_sectors.to_le_bytes());
    Ok(())
}

pub fn candidate(d: &mut impl Device) -> Result<()> {
    if d.read_only() {
        return Err(Error::Unsupported);
    }
    let total = d.sectors();
    if total < MIN_SECTORS {
        return Err(Error::Size);
    }
    let mut edges = [0; 34 * SECTOR];
    for start in [0, total - 34] {
        d.read(start, &mut edges)?;
        if occupied(&edges) {
            return Err(Error::Occupied);
        }
    }
    Ok(())
}

pub(super) fn write_checked(
    d: &mut impl Device,
    lba: u64,
    data: &[u8],
    scratch: &mut [u8; CHUNK],
) -> Result<()> {
    let check = scratch.get_mut(..data.len()).ok_or(Error::Size)?;
    d.write(lba, data)?;
    d.read(lba, check)?;
    if check != data {
        return Err(Error::Verification);
    }
    Ok(())
}

fn percent(current: u64, total: u64) -> u8 {
    ((u128::from(current) * 100) / u128::from(total)) as u8
}

fn write_blob_checked(
    d: &mut impl Device,
    start_lba: u64,
    data: &[u8],
    scratch: &mut [u8; CHUNK],
    mut on_chunk: impl FnMut(usize),
) -> Result<()> {
    for (i, piece) in data.chunks(CHUNK).enumerate() {
        let pos = i * CHUNK;
        let lba = start_lba + (pos / SECTOR) as u64;
        if piece.len().is_multiple_of(SECTOR) {
            write_checked(d, lba, piece, scratch)?;
        } else {
            let len = piece.len().next_multiple_of(SECTOR);
            let mut end = [0u8; CHUNK];
            end[..piece.len()].copy_from_slice(piece);
            write_checked(d, lba, &end[..len], scratch)?;
        }
        on_chunk(pos + piece.len());
    }
    Ok(())
}

fn zero_vault_header(d: &mut impl Device, data_lba: u64, scratch: &mut [u8; CHUNK]) -> Result<()> {
    // Zero the two alternating 16 KiB + 512 B vault slots (66 sectors) so vault::fresh_at starts clean.
    let zero = [0u8; 34 * SECTOR];
    write_checked(d, data_lba, &zero, scratch)?;
    write_checked(d, data_lba + 34, &zero, scratch)?;
    Ok(())
}

/// Backward-compatible blank-disk installer entry point (used by portable unit tests).
pub fn install(
    d: &mut impl Device,
    record: &Record,
    efi: &[u8],
    progress: impl FnMut(Progress) -> bool,
) -> Result<()> {
    let payloads = BootPayloads {
        mbr: &[],
        stage2: &[],
        uefi_boot: &[],
        kernel: efi,
    };
    install_payloads(d, record, &payloads, progress)
}

/// Installs Lumen onto a blank disk with hybrid UEFI + Legacy BIOS bootloaders.
pub fn install_payloads(
    d: &mut impl Device,
    record: &Record,
    payloads: &BootPayloads<'_>,
    mut progress: impl FnMut(Progress) -> bool,
) -> Result<()> {
    if !record.matches(payloads.kernel) {
        return Err(Error::Verification);
    }
    candidate(d)?;
    let total = d.sectors();
    let mut scratch = [0; CHUNK];
    let mut lba = 0;
    let mut last = None;
    while lba < total {
        let n = (total - lba).min((CHUNK / SECTOR) as u64);
        let piece = &mut scratch[..n as usize * SECTOR];
        d.read(lba, piece)?;
        if occupied(piece) {
            return Err(Error::Occupied);
        }
        lba += n;
        let status = Progress::Checking(percent(lba, total));
        if last != Some(status) {
            if !progress(status) {
                return Err(Error::Interrupted);
            }
            last = Some(status);
        }
    }
    if d.sectors() != total {
        return Err(Error::Size);
    }
    candidate(d)?;

    // Write kernel payload at cluster FIRST (fat::PAYLOAD)
    write_blob_checked(d, fat::PAYLOAD, payloads.kernel, &mut scratch, |done| {
        let status = Progress::Copying(percent(done as u64, payloads.kernel.len() as u64));
        if last != Some(status) {
            progress(status);
            last = Some(status);
        }
    })?;

    progress(Progress::Verifying);

    // Write BIOS Stage 2 into GPT BIOS Boot Partition (LBA 34..545) if provided.
    let has_bios = !payloads.mbr.is_empty() && !payloads.stage2.is_empty();
    if has_bios {
        let stage2_sectors = payloads.stage2.len().div_ceil(SECTOR) as u64;
        if stage2_sectors > BIOS_BOOT_SECTORS {
            return Err(Error::Size);
        }
        write_blob_checked(d, BIOS_BOOT_START, payloads.stage2, &mut scratch, |_| {})?;
    }

    fat::format_at(
        d,
        ESP,
        fat::DEFAULT_RESERVED,
        record,
        payloads.uefi_boot,
        &mut scratch,
    )?;
    d.flush()?;

    let mut gpt = Headers::new(total, record.disk);
    if has_bios {
        let stage2_sectors = payloads.stage2.len().div_ceil(SECTOR) as u16;
        patch_mbr(payloads.mbr, BIOS_BOOT_START, stage2_sectors, &mut gpt.mbr)?;
    }

    write_checked(d, total - 33, &gpt.table, &mut scratch)?;
    write_checked(d, total - 1, &gpt.backup, &mut scratch)?;
    d.flush()?;
    write_checked(d, 2, &gpt.table, &mut scratch)?;
    write_checked(d, 1, &gpt.primary, &mut scratch)?;
    write_checked(d, 0, &gpt.mbr, &mut scratch)?;
    d.flush()?;
    recognize(d, record)
}

/// Executes either a blank-disk standalone install or a non-destructive GPT/MBR dual-boot install.
pub fn install_with_plan(
    d: &mut impl Device,
    mode: InstallMode,
    disk_id: Id,
    payloads: &BootPayloads<'_>,
    mut progress: impl FnMut(Progress) -> bool,
) -> Result<Record> {
    match mode {
        InstallMode::BlankStandalone => {
            let record = Record::new(BootKind::Installed, disk_id, payloads.kernel)
                .ok_or(Error::Verification)?;
            install_payloads(d, &record, payloads, progress)?;
            Ok(record)
        }
        InstallMode::DualBootGpt {
            esp_lba,
            esp_sectors,
            esp_hosts_kernel,
            boot_lba,
            data_lba,
            data_sectors,
            bios_stage2_lba,
            ..
        } => {
            let record = Record::new(BootKind::Installed, disk_id, payloads.kernel)
                .ok_or(Error::Verification)?
                .with_layout(DiskLayout::DualGpt, boot_lba, data_lba, data_sectors);
            let mut scratch = [0u8; CHUNK];
            let mut last = None;

            // Quick verification of target unallocated region (readability check, cancellable)
            let check_end = data_lba + data_sectors.min(4096);
            let mut lba = data_lba;
            while lba < check_end {
                let n = (check_end - lba).min((CHUNK / SECTOR) as u64);
                d.read(lba, &mut scratch[..n as usize * SECTOR])?;
                lba += n;
                let status = Progress::Checking(percent(lba - data_lba, check_end - data_lba));
                if last != Some(status) {
                    if !progress(status) {
                        return Err(Error::Interrupted);
                    }
                    last = Some(status);
                }
            }

            // Initialize clean encrypted data partition vault slots (strictly inside free space).
            zero_vault_header(d, data_lba, &mut scratch)?;

            let encoded_cfg = record.encode();
            if esp_hosts_kernel {
                progress(Progress::Copying(25));
                let elba = esp_lba.ok_or(Error::Layout)?;
                let writer = FatWriter::mount(d, elba, esp_sectors)?;
                writer.install_lumen_files(
                    d,
                    payloads.uefi_boot,
                    Some(payloads.kernel),
                    Some(&encoded_cfg),
                    &mut scratch,
                )?;
                progress(Progress::Copying(100));
            } else {
                // Format dedicated Lumen System FAT32 partition inside free space
                let payload_start = fat::payload_lba(boot_lba, fat::DEFAULT_RESERVED);
                write_blob_checked(d, payload_start, payloads.kernel, &mut scratch, |done| {
                    let status =
                        Progress::Copying(percent(done as u64, payloads.kernel.len() as u64));
                    if last != Some(status) {
                        progress(status);
                        last = Some(status);
                    }
                })?;
                fat::format_at(
                    d,
                    boot_lba,
                    fat::DEFAULT_RESERVED,
                    &record,
                    payloads.uefi_boot,
                    &mut scratch,
                )?;
                // Also install thin UEFI Boot Manager onto existing ESP if present (so UEFI boots our menu).
                if let Some(elba) = esp_lba {
                    if !payloads.uefi_boot.is_empty() {
                        if let Ok(writer) = FatWriter::mount(d, elba, esp_sectors) {
                            let _ = writer.install_lumen_files(
                                d,
                                payloads.uefi_boot,
                                None,
                                None,
                                &mut scratch,
                            );
                        }
                    }
                }
            }

            progress(Progress::Verifying);

            // Install optional BIOS Stage 2 into unused LBA 34..545 GPT gap + patch Protective MBR 0..440
            let has_bios = bios_stage2_lba.is_some()
                && !payloads.mbr.is_empty()
                && !payloads.stage2.is_empty();
            if let Some(s2_lba) = bios_stage2_lba {
                if has_bios {
                    let s2_sectors = payloads.stage2.len().div_ceil(SECTOR) as u64;
                    if s2_sectors > BIOS_BOOT_SECTORS {
                        return Err(Error::Size);
                    }
                    write_blob_checked(d, s2_lba, payloads.stage2, &mut scratch, |_| {})?;
                }
            }

            // Append ONLY Lumen's new partition(s) to the existing GPT table (keeping existing OS partitions untouched!).
            let mut adds_buf = [
                NewPartition {
                    kind: gpt::LUMEN_GUID,
                    tag: 2,
                    first: data_lba,
                    last: data_lba + data_sectors - 1,
                    name: "Lumen Data",
                },
                NewPartition {
                    kind: gpt::ESP_GUID,
                    tag: 1,
                    first: boot_lba,
                    last: boot_lba + ESP_SECTORS - 1,
                    name: "Lumen System",
                },
                NewPartition {
                    kind: gpt::BIOS_BOOT_GUID,
                    tag: 3,
                    first: BIOS_BOOT_START,
                    last: BIOS_BOOT_START + BIOS_BOOT_SECTORS - 1,
                    name: "Lumen BIOS Boot",
                },
            ];
            let mut add_count = 1usize;
            if !esp_hosts_kernel {
                add_count = 2;
            }
            if has_bios {
                if add_count == 1 {
                    adds_buf[1] = adds_buf[2];
                    add_count = 2;
                } else {
                    add_count = 3;
                }
            }
            gpt::append_partitions(d, disk_id, &adds_buf[..add_count], &mut scratch)?;

            if let Some(s2_lba) = bios_stage2_lba {
                if has_bios {
                    let mut mbr = [0u8; SECTOR];
                    d.read(0, &mut mbr)?;
                    let s2_sectors = payloads.stage2.len().div_ceil(SECTOR) as u16;
                    patch_mbr(payloads.mbr, s2_lba, s2_sectors, &mut mbr)?;
                    write_checked(d, 0, &mbr, &mut scratch)?;
                    d.flush()?;
                }
            }

            recognize(d, &record)?;
            Ok(record)
        }
        InstallMode::DualBootMbr {
            boot_lba,
            boot_sectors,
            data_lba,
            data_sectors,
            bios_stage2_lba,
            stage2_in_boot_reserved,
            ..
        } => {
            let record = Record::new(BootKind::Installed, disk_id, payloads.kernel)
                .ok_or(Error::Verification)?
                .with_layout(DiskLayout::DualMbr, boot_lba, data_lba, data_sectors);
            let mut scratch = [0u8; CHUNK];
            let mut last = None;

            let check_end = data_lba + data_sectors.min(4096);
            let mut lba = data_lba;
            while lba < check_end {
                let n = (check_end - lba).min((CHUNK / SECTOR) as u64);
                d.read(lba, &mut scratch[..n as usize * SECTOR])?;
                lba += n;
                let status = Progress::Checking(percent(lba - data_lba, check_end - data_lba));
                if last != Some(status) {
                    if !progress(status) {
                        return Err(Error::Interrupted);
                    }
                    last = Some(status);
                }
            }

            zero_vault_header(d, data_lba, &mut scratch)?;

            let reserved = if stage2_in_boot_reserved {
                fat::STAGE2_RESERVED
            } else {
                fat::DEFAULT_RESERVED
            };
            let payload_start = fat::payload_lba(boot_lba, reserved);
            write_blob_checked(d, payload_start, payloads.kernel, &mut scratch, |done| {
                let status = Progress::Copying(percent(done as u64, payloads.kernel.len() as u64));
                if last != Some(status) {
                    progress(status);
                    last = Some(status);
                }
            })?;

            progress(Progress::Verifying);

            fat::format_at(
                d,
                boot_lba,
                reserved,
                &record,
                payloads.uefi_boot,
                &mut scratch,
            )?;

            let has_bios = !payloads.mbr.is_empty() && !payloads.stage2.is_empty();
            if has_bios {
                let s2_sectors = payloads.stage2.len().div_ceil(SECTOR) as u64;
                if s2_sectors > BIOS_BOOT_SECTORS {
                    return Err(Error::Size);
                }
                write_blob_checked(d, bios_stage2_lba, payloads.stage2, &mut scratch, |_| {})?;
            }
            d.flush()?;

            // Update MBR: keep ALL existing partition entries untouched, add 0x0C (Boot) + 0x4C (Data) in free slots.
            let mut mbr = [0u8; SECTOR];
            d.read(0, &mut mbr)?;
            if mbr[510] != 0x55 || mbr[511] != 0xaa {
                return Err(Error::Layout);
            }
            let new_parts = [
                (0x0cu8, boot_lba, boot_sectors),
                (MBR_LUMEN_DATA_TYPE, data_lba, data_sectors),
            ];
            for (ptype, start, len) in new_parts {
                let mut placed = false;
                for slot in mbr[446..510].chunks_exact_mut(16) {
                    if slot[4] == 0 {
                        slot.fill(0);
                        slot[0] = 0x00; // Do not flip existing OS active flag; Lumen MBR loads Stage 2 directly!
                        slot[1..4].copy_from_slice(&plan::mbr_chs(start));
                        slot[4] = ptype;
                        slot[5..8].copy_from_slice(&plan::mbr_chs(start + len - 1));
                        put32(slot, 8, start as u32);
                        put32(slot, 12, len as u32);
                        placed = true;
                        break;
                    }
                }
                if !placed {
                    return Err(Error::Size);
                }
            }
            if has_bios {
                let s2_sectors = payloads.stage2.len().div_ceil(SECTOR) as u16;
                patch_mbr(payloads.mbr, bios_stage2_lba, s2_sectors, &mut mbr)?;
            }
            write_checked(d, 0, &mbr, &mut scratch)?;
            d.flush()?;

            recognize(d, &record)?;
            Ok(record)
        }
    }
}

pub fn recognize(d: &mut impl Device, record: &Record) -> Result<()> {
    let total = d.sectors();
    if total < MIN_SECTORS {
        return Err(Error::Size);
    }
    match record.layout {
        DiskLayout::StandaloneGpt => {
            let mut block = [0; SECTOR];
            d.read(fat::RECORD, &mut block)?;
            if Record::decode(&block) != Some(*record) {
                return Err(Error::Layout);
            }
            let gpt = Headers::new(total, record.disk);
            let mut table = [0; super::gpt::TABLE];
            for (lba, data) in [(1, &gpt.primary), (total - 1, &gpt.backup)] {
                d.read(lba, &mut block)?;
                if block != *data {
                    return Err(Error::Layout);
                }
            }
            for lba in [2, total - 33] {
                d.read(lba, &mut table)?;
                if table != gpt.table {
                    return Err(Error::Layout);
                }
            }
            if record.kind == BootKind::Installed {
                d.read(0, &mut block)?;
                if block[446..] != gpt.mbr[446..] {
                    return Err(Error::Layout);
                }
            }
            Ok(())
        }
        DiskLayout::DualGpt => {
            gpt::verify_dual(d, record.data_lba, record.data_sectors)?;
            let max_boot = total.saturating_sub(record.boot_lba);
            let fat = FatWriter::mount(d, record.boot_lba, max_boot)?;
            let cfg = fat.read_lumen_cfg(d)?;
            if Record::decode(&cfg) != Some(*record) {
                return Err(Error::Layout);
            }
            Ok(())
        }
        DiskLayout::DualMbr => {
            let mut mbr = [0u8; SECTOR];
            d.read(0, &mut mbr)?;
            if mbr[510] != 0x55 || mbr[511] != 0xaa {
                return Err(Error::Layout);
            }
            let has_data = mbr[446..510].chunks_exact(16).any(|e| {
                e[4] == MBR_LUMEN_DATA_TYPE
                    && u64::from(u32::from_le_bytes([e[8], e[9], e[10], e[11]])) == record.data_lba
                    && u64::from(u32::from_le_bytes([e[12], e[13], e[14], e[15]]))
                        == record.data_sectors
            });
            if !has_data {
                return Err(Error::Layout);
            }
            let max_boot = total.saturating_sub(record.boot_lba);
            let fat = FatWriter::mount(d, record.boot_lba, max_boot)?;
            let cfg = fat.read_lumen_cfg(d)?;
            if Record::decode(&cfg) != Some(*record) {
                return Err(Error::Layout);
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_media_cannot_be_install_targets() {
        struct Locked;

        impl Device for Locked {
            fn sectors(&self) -> u64 {
                MIN_SECTORS
            }

            fn read_only(&self) -> bool {
                true
            }

            fn read(&mut self, _: u64, _: &mut [u8]) -> Result<()> {
                panic!()
            }

            fn write(&mut self, _: u64, _: &[u8]) -> Result<()> {
                panic!()
            }

            fn flush(&mut self) -> Result<()> {
                panic!()
            }
        }

        assert_eq!(candidate(&mut Locked), Err(Error::Unsupported));
        assert_eq!(plan::inspect(&mut Locked, 4096), Err(Error::Unsupported));
    }

    #[test]
    fn blank_scan_catches_unaligned_words_and_short_tails() {
        let mut bytes = [0u8; 521];
        for len in 512..520 {
            assert!(!super::occupied(&bytes[1..=len]));
            for i in 1..=len {
                bytes[i] = 1;
                assert!(super::occupied(&bytes[1..=len]));
                bytes[i] = 0;
            }
        }
    }
}
