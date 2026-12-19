#![no_std]
#![no_main]

mod bios;

use bios::BiosDisk;
use core::arch::asm;
use lumen_boot_common::{
    config::{BootConfig, CustomTarget, FixedStr},
    disk::{
        describe_bios_target, has_boot_code, inspect_partition, scan_partitions, BlockRead,
        DetectedOs, Fat32, MAX_PARTITIONS,
    },
    memory,
    menu::{render_framebuffer, render_text_grid, MenuAction, MenuState, Target},
    pe::PeInfo,
    Boot, BootKind, Firmware, Record, Region, Video, BOOT_BANKS, BOOT_MAGIC, EXTRA_BANKS,
    FIXED_PAGES, FLAG_FORCE_LIVE, FLAG_FRENCH_KBD, FLAG_SAFE_VIDEO, MAX_BANKS, PAGE, SECTOR,
    STACK_PAGES,
};

const MEMORY_KIB: usize = 19 * 1024;
const TARGET_BYTES: usize = 96 * 1024 * 1024;
const STAGE2_PROTECTED_END: usize = 0x0040_0000; // Reserve 0..4 MiB while BIOS Stage 2 runs at 2 MiB

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log!("BIOS BOOT PANIC {}", info);
    loop {
        unsafe {
            asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}

unsafe fn draw_menu(state: &MenuState, video: Option<Video>) {
    if let Some(video) = video {
        let fb = video.address as *mut u8;
        let bpp = video.format.bytes();
        let stride = video.stride;
        render_framebuffer(state, video, |x, y, rgb| {
            let packed = video.format.packed(rgb, x, y);
            let dst = fb.add((y * stride + x) * bpp);
            match bpp {
                4 => dst.cast::<u32>().write_volatile(packed),
                3 => {
                    dst.write_volatile(packed as u8);
                    dst.add(1).write_volatile((packed >> 8) as u8);
                    dst.add(2).write_volatile((packed >> 16) as u8);
                }
                2 => dst.cast::<u16>().write_volatile(packed as u16),
                _ => dst.write_volatile(packed as u8),
            }
        });
    } else {
        let mut grid = [[b' '; 80]; 25];
        render_text_grid(state, &mut grid);
        let sel_row = if state.count > 0 {
            let scroll = state.selected.saturating_sub(13);
            Some(4 + (state.selected - scroll))
        } else {
            None
        };
        bios::render_vga_text(&grid, sel_row);
    }
}

fn read_boot_config(disk: &mut BiosDisk, fat: &Fat32) -> BootConfig {
    let Some(entry) = fat
        .lookup(disk, r"\EFI\LUMEN\BOOT.CFG")
        .or_else(|| fat.lookup(disk, r"\BOOT.CFG"))
    else {
        return BootConfig::default();
    };
    let mut buf = [0u8; 4096];
    let len = entry.size.min(buf.len());
    let mut clamped = entry;
    clamped.size = len;
    if fat.read_file(disk, clamped, &mut buf[..len]).is_none() {
        return BootConfig::default();
    }
    match core::str::from_utf8(&buf[..len]) {
        Ok(text) => BootConfig::parse(text),
        Err(_) => BootConfig::default(),
    }
}

fn push_lumen_entries(
    menu: &mut MenuState,
    drive: u8,
    is_cd: bool,
    part_lba: u64,
    rec: Record,
    primary: bool,
) {
    let (title, detail) = if primary {
        match rec.kind {
            BootKind::Setup => ("Lumen Setup", "Install or try Lumen (Legacy BIOS)"),
            BootKind::Installed => ("Lumen", "Installed system (Legacy BIOS)"),
            BootKind::Lab => ("Lumen Lab", "Automated verification build (BIOS)"),
        }
    } else {
        match rec.kind {
            BootKind::Installed => ("Lumen (Other disk)", "Installed system on secondary drive"),
            BootKind::Setup => (
                "Lumen Setup (Other media)",
                "Setup media on secondary drive",
            ),
            BootKind::Lab => (
                "Lumen Lab (Other disk)",
                "Verification build on secondary drive",
            ),
        }
    };
    menu.push(
        title,
        detail,
        Target::LumenBios {
            drive,
            is_cd,
            part_lba,
            flags: 0,
        },
    );
    if primary {
        if rec.kind == BootKind::Setup {
            menu.push(
                "Lumen (Try without installing)",
                "Start live desktop directly without modifying disks",
                Target::LumenBios {
                    drive,
                    is_cd,
                    part_lba,
                    flags: FLAG_FORCE_LIVE,
                },
            );
        }
        menu.push(
            "Lumen (Safe graphics)",
            "Use BIOS VBE linear framebuffer without GPU acceleration",
            Target::LumenBios {
                drive,
                is_cd,
                part_lba,
                flags: FLAG_SAFE_VIDEO,
            },
        );
    }
}

unsafe fn populate_menu(boot_drive: u8, is_cd: bool, cd_esp_lba: u32) -> MenuState {
    let mut primary_rec: Option<(Record, u64)> = None;
    let mut cfg = BootConfig::default();

    // 1. Check primary boot medium first (either El Torito CD ESP or boot hard drive).
    if is_cd {
        let mut cd = BiosDisk {
            drive: boot_drive,
            is_cd: true,
            cd_esp_lba,
        };
        if let Some(fat) = Fat32::mount(&mut cd, 0) {
            if let Some(rec) = fat.read_record(&mut cd) {
                primary_rec = Some((rec, 0));
                cfg = read_boot_config(&mut cd, &fat);
            }
        }
    } else {
        let mut hd = BiosDisk {
            drive: boot_drive,
            is_cd: false,
            cd_esp_lba: 0,
        };
        let mut parts = [None; MAX_PARTITIONS];
        let count = scan_partitions(&mut hd, &mut parts);
        for part in parts[..count].iter().flatten() {
            if let Some(fat) = Fat32::mount(&mut hd, part.start_lba) {
                if let Some(rec) = fat.read_record(&mut hd) {
                    primary_rec = Some((rec, part.start_lba));
                    cfg = read_boot_config(&mut hd, &fat);
                    break;
                }
            }
        }
    }

    let timeout = cfg.timeout.unwrap_or(match primary_rec {
        Some((r, _)) => r.timeout,
        None => 5,
    });
    let mut menu = MenuState::new(Firmware::Bios, timeout);
    if let Some(fr) = cfg.french_kbd {
        menu.french_kbd = fr;
    }

    if let Some((rec, part_lba)) = primary_rec {
        push_lumen_entries(&mut menu, boot_drive, is_cd, part_lba, rec, true);
    }

    // 2. Scan BIOS hard disks 0x80..0x87 for dual-boot OSes and secondary Lumen installs.
    for drive in 0x80u8..0x88u8 {
        if !bios::drive_has_edd(drive) {
            continue;
        }
        let mut hd = BiosDisk {
            drive,
            is_cd: false,
            cd_esp_lba: 0,
        };
        let mut mbr = [0u8; SECTOR];
        if !hd.read_sectors(0, &mut mbr) {
            continue;
        }
        let mut parts = [None; MAX_PARTITIONS];
        let count = scan_partitions(&mut hd, &mut parts);
        let mut added_on_drive = false;
        for part in parts[..count].iter().flatten() {
            let Some(os) = inspect_partition(&mut hd, part) else {
                continue;
            };
            match os {
                DetectedOs::Lumen(rec) => {
                    if !is_cd
                        && drive == boot_drive
                        && primary_rec.is_some_and(|(_, lba)| lba == part.start_lba)
                    {
                        continue;
                    }
                    push_lumen_entries(&mut menu, drive, false, part.start_lba, rec, false);
                    added_on_drive = true;
                }
                DetectedOs::Windows => {
                    let detail = describe_bios_target(drive, part.start_lba, "NTFS volume");
                    menu.push(
                        "Windows",
                        detail.as_str(),
                        Target::ChainloadBiosVbr {
                            drive,
                            lba: part.start_lba,
                            mbr_entry: part.mbr_entry,
                        },
                    );
                    added_on_drive = true;
                }
                DetectedOs::Linux => {
                    let detail = describe_bios_target(drive, part.start_lba, "Linux partition");
                    menu.push(
                        "Linux",
                        detail.as_str(),
                        Target::ChainloadBiosVbr {
                            drive,
                            lba: part.start_lba,
                            mbr_entry: part.mbr_entry,
                        },
                    );
                    added_on_drive = true;
                }
                DetectedOs::OtherBootable => {
                    let detail = describe_bios_target(drive, part.start_lba, "Bootable partition");
                    menu.push(
                        "Other OS (Partition)",
                        detail.as_str(),
                        Target::ChainloadBiosVbr {
                            drive,
                            lba: part.start_lba,
                            mbr_entry: part.mbr_entry,
                        },
                    );
                    added_on_drive = true;
                }
            }
        }
        // If another hard disk has a non-Lumen executable MBR, offer whole-disk chainloading.
        if (is_cd || drive != boot_drive) && !added_on_drive && has_boot_code(&mbr) {
            let mut detail = FixedStr::<64>::from_text("Chainload MBR on BIOS disk 0x");
            detail.push_hex_u8(drive);
            menu.push(
                "Other OS (Disk MBR)",
                detail.as_str(),
                Target::ChainloadBiosMbr { drive },
            );
        }
    }

    // 3. Custom BOOT.CFG BIOS entries
    for entry in cfg.entries[..cfg.entry_count].iter().flatten() {
        match entry.target {
            CustomTarget::BiosVbr { drive, lba } => {
                let detail = describe_bios_target(drive, lba, "Custom VBR");
                menu.push(
                    entry.label.as_str(),
                    detail.as_str(),
                    Target::ChainloadBiosVbr {
                        drive,
                        lba,
                        mbr_entry: [0; 16],
                    },
                );
            }
            CustomTarget::BiosMbr { drive } => {
                let mut detail = FixedStr::<64>::from_text("Custom MBR on BIOS disk 0x");
                detail.push_hex_u8(drive);
                menu.push(
                    entry.label.as_str(),
                    detail.as_str(),
                    Target::ChainloadBiosMbr { drive },
                );
            }
            CustomTarget::UefiPath(_) => {}
        }
    }

    menu.push("Reboot", "Restart computer", Target::Reboot);
    menu.push("Shut down", "Power off computer", Target::Shutdown);

    if let Some(def) = cfg.default_entry {
        menu.set_default(def);
    }
    menu
}

unsafe fn carve_block(
    free: &[Region],
    protected: &mut [Region; 16],
    prot_count: &mut usize,
    bytes: usize,
) -> Option<usize> {
    let need = bytes.next_multiple_of(PAGE);
    let carved = memory::carve_free::<8>(free, &protected[..*prot_count], usize::MAX);
    // Pick the smallest usable bank that fits `need` to reduce fragmentation.
    let region = carved
        .iter()
        .filter(|r| r.bytes >= need)
        .min_by_key(|r| r.bytes)?;
    let addr = region.base;
    if *prot_count < protected.len() {
        protected[*prot_count] = Region {
            base: addr,
            bytes: need,
        };
        *prot_count += 1;
    }
    Some(addr)
}

struct BootContext<'a> {
    video: Option<Video>,
    usable: &'a [Region],
    memory_mib: usize,
    cd_esp_lba: u32,
}

unsafe fn boot_lumen(drive: u8, is_cd: bool, part_lba: u64, flags: u32, ctx: &BootContext<'_>) {
    let Some(video) = ctx.video else {
        log!("BOOT failed: no BIOS VBE linear framebuffer available");
        return;
    };
    let mut disk = BiosDisk {
        drive,
        is_cd,
        cd_esp_lba: ctx.cd_esp_lba,
    };
    let Some(fat) = Fat32::mount(&mut disk, part_lba) else {
        log!("BOOT failed: cannot mount FAT32 partition");
        return;
    };
    let Some(record) = fat.read_record(&mut disk) else {
        log!("BOOT failed: invalid or missing LUMEN.CFG");
        return;
    };
    let Some(kernel_entry) = fat
        .lookup(&mut disk, r"\EFI\LUMEN\LUMEN.EFI")
        .or_else(|| fat.lookup(&mut disk, r"\EFI\BOOT\BOOTX64.EFI"))
    else {
        log!("BOOT failed: LUMEN.EFI not found");
        return;
    };
    if kernel_entry.size != record.bytes {
        log!("BOOT record or EFI size mismatch");
        return;
    }

    // Reserve Stage 2 runtime (0..4 MiB) and framebuffer aperture while allocating kernel regions.
    let mut protected = [Region::default(); 16];
    let mut prot_count = 0usize;
    protected[prot_count] = Region {
        base: 0,
        bytes: STAGE2_PROTECTED_END,
    };
    prot_count += 1;
    let scanout = (video.stride * video.height).max(1920 * 1080) * video.format.bytes();
    protected[prot_count] = Region {
        base: video.address,
        bytes: scanout,
    };
    prot_count += 1;

    // Peek first page of LUMEN.EFI to read SizeOfImage
    let mut hdr_buf = [0u8; PAGE];
    let mut hdr_entry = kernel_entry;
    hdr_entry.size = PAGE.min(kernel_entry.size);
    if fat
        .read_file(&mut disk, hdr_entry, &mut hdr_buf[..hdr_entry.size])
        .is_none()
    {
        return;
    }
    let pe_off =
        u32::from_le_bytes([hdr_buf[0x3c], hdr_buf[0x3d], hdr_buf[0x3e], hdr_buf[0x3f]]) as usize;
    if pe_off + 24 + 64 > hdr_entry.size || &hdr_buf[pe_off..pe_off + 4] != b"PE\0\0" {
        return;
    }
    let image_size = u32::from_le_bytes([
        hdr_buf[pe_off + 24 + 56],
        hdr_buf[pe_off + 24 + 57],
        hdr_buf[pe_off + 24 + 58],
        hdr_buf[pe_off + 24 + 59],
    ]) as usize;
    if !(PAGE * 2..=lumen_boot_common::MAX_EFI).contains(&image_size)
        || !image_size.is_multiple_of(PAGE)
    {
        return;
    }

    let Some(image_base) = carve_block(ctx.usable, &mut protected, &mut prot_count, image_size)
    else {
        log!("BOOT failed: cannot allocate kernel image pages");
        return;
    };
    let Some(map) = carve_block(
        ctx.usable,
        &mut protected,
        &mut prot_count,
        FIXED_PAGES * PAGE,
    ) else {
        log!("BOOT failed: cannot allocate kernel stack");
        return;
    };
    let stack = map + PAGE;

    // Carve primary BOOT_BANKS from remaining E820 free RAM.
    let loaded_bytes = image_size.min(48 * 1024 * 1024);
    let extra = loaded_bytes.saturating_sub(16 * 1024 * 1024).div_ceil(PAGE);
    let target = 76 * 1024 * 1024 + extra * PAGE;
    let boot_banks = memory::carve_free::<BOOT_BANKS>(ctx.usable, &protected[..prot_count], target);
    let mut banks = [Region::default(); MAX_BANKS];
    banks[..BOOT_BANKS].copy_from_slice(&boot_banks);
    for b in boot_banks.iter().filter(|b| b.bytes != 0) {
        if prot_count < protected.len() {
            protected[prot_count] = *b;
            prot_count += 1;
        }
    }
    let total: usize = banks[..BOOT_BANKS].iter().map(|b| b.bytes).sum();
    log!(
        "BIOS page pool={}KiB banks={}",
        total / 1024,
        banks.iter().filter(|b| b.bytes != 0).count()
    );

    // Read raw LUMEN.EFI directly into a reserved bank (tail if Setup + enough RAM, head otherwise).
    let file_size_aligned = record.bytes.next_multiple_of(PAGE);
    let Some((source_bank, source_region)) = banks[..BOOT_BANKS]
        .iter()
        .enumerate()
        .filter(|(_, r)| r.bytes >= file_size_aligned)
        .min_by_key(|(_, r)| r.bytes)
        .map(|(i, r)| (i, *r))
    else {
        log!("BOOT failed: no bank large enough for kernel payload");
        return;
    };
    let can_unlock = banks[..BOOT_BANKS]
        .iter()
        .any(|b| b.bytes >= MEMORY_KIB * 1024);
    let pinned = record.kind == BootKind::Setup && can_unlock;
    let offset = if pinned {
        source_region.bytes - file_size_aligned
    } else {
        0
    };
    let raw_buf =
        core::slice::from_raw_parts_mut((source_region.base + offset) as *mut u8, record.bytes);
    if fat.read_file(&mut disk, kernel_entry, raw_buf).is_none() || !record.matches(raw_buf) {
        log!("BOOT record or EFI checksum failure");
        return;
    }

    let Some(pe) = PeInfo::parse(raw_buf) else {
        log!("BOOT failed: malformed PE32+ kernel");
        return;
    };
    if pe.image_size != image_size {
        return;
    }
    let dst = core::slice::from_raw_parts_mut(image_base as *mut u8, image_size);
    let Some(loaded) = pe.load_into(raw_buf, dst, image_base) else {
        log!("BOOT failed: PE relocation or KernelHeader check failed");
        return;
    };

    let source_bytes = if pinned { record.bytes } else { 0 };
    if record.kind == BootKind::Setup && source_bytes == 0 {
        log!("BIOS live-only boot, image verified and released");
    }

    // Reclaim any remaining E820 RAM up to TARGET_BYTES into EXTRA_BANKS (including 1..4 MiB after handoff!).
    let budget = TARGET_BYTES.saturating_sub(total);
    if budget > 0 {
        // After jumping to kernel, Stage 2 (1..4 MiB) is no longer needed; keep only kernel/stack/banks/fb protected.
        let mut final_prot = [Region::default(); BOOT_BANKS + 3];
        final_prot[..BOOT_BANKS].copy_from_slice(&banks[..BOOT_BANKS]);
        final_prot[BOOT_BANKS] = Region {
            base: loaded.base,
            bytes: loaded.image_size.next_multiple_of(PAGE),
        };
        final_prot[BOOT_BANKS + 1] = Region {
            base: map,
            bytes: FIXED_PAGES * PAGE,
        };
        final_prot[BOOT_BANKS + 2] = Region {
            base: video.address,
            bytes: scanout,
        };
        let extra_banks = memory::carve_free::<EXTRA_BANKS>(ctx.usable, &final_prot, budget);
        banks[BOOT_BANKS..].copy_from_slice(&extra_banks);
    }

    let pixel_bytes = if total >= 36 * 1024 * 1024 { 8 } else { 4 };
    let frame = (video.width * video.height * 4).next_multiple_of(PAGE);
    let largest = banks[..BOOT_BANKS]
        .iter()
        .enumerate()
        .map(|(i, b)| {
            b.bytes
                - if i == source_bank {
                    source_bytes.next_multiple_of(PAGE)
                } else {
                    0
                }
        })
        .max()
        .unwrap_or(0);
    if total
        < source_bytes.next_multiple_of(PAGE)
            + video.width * video.height * pixel_bytes
            + 8 * 1024 * 1024
        || largest < frame + 1024 * 1024
    {
        log!(
            "BOOT insufficient physical workspace largest={}KiB frame={}KiB pinned={}KiB",
            largest / 1024,
            frame / 1024,
            source_bytes / 1024
        );
        return;
    }

    log!("BIOS mode={:?} verified=true", record.kind);
    log!(
        "BIOS bytes={} video={}x{} stride={}",
        loaded.image_size,
        video.width,
        video.height,
        video.stride
    );

    let boot = Boot {
        magic: BOOT_MAGIC,
        firmware: Firmware::Bios,
        _pad0: [0; 3],
        flags,
        image: loaded.base,
        image_bytes: loaded.image_size,
        banks,
        source_bank,
        stack,
        video,
        memory_mib: ctx.memory_mib,
        record,
        source_bytes,
    };

    asm!("cli", options(nostack, nomem));
    let param = map as *mut Boot;
    param.write(boot);
    let entry_fn = loaded.entry;
    asm!(
        "mov rsp, {top}",
        "sub rsp, 32",
        "call {entry}",
        "ud2",
        top = in(reg) boot.stack + (STACK_PAGES + 1) * PAGE,
        in("rcx") param,
        entry = in(reg) entry_fn,
        options(noreturn)
    );
}

unsafe fn chainload_vbr(drive: u8, lba: u64, mbr_entry: [u8; 16]) -> bool {
    let mut disk = BiosDisk {
        drive,
        is_cd: false,
        cd_esp_lba: 0,
    };
    let mut vbr = [0u8; SECTOR];
    if !disk.read_sectors(lba, &mut vbr) || vbr[510] != 0x55 || vbr[511] != 0xaa {
        return false;
    }
    // Place the 16-byte MBR partition table entry at 0x0000:0x07BE (standard DS:SI handoff).
    let entry_dst = 0x07be as *mut u8;
    core::ptr::copy_nonoverlapping(mbr_entry.as_ptr(), entry_dst, 16);
    // Copy VBR to 0x0000:0x7C00 and jump in 16-bit real mode!
    core::ptr::copy_nonoverlapping(vbr.as_ptr(), 0x7c00 as *mut u8, SECTOR);
    bios::chainload(drive, 0x07be)
}

unsafe fn chainload_mbr(drive: u8) -> bool {
    let mut disk = BiosDisk {
        drive,
        is_cd: false,
        cd_esp_lba: 0,
    };
    let mut mbr = [0u8; SECTOR];
    if !disk.read_sectors(0, &mut mbr) || mbr[510] != 0x55 || mbr[511] != 0xaa {
        return false;
    }
    core::ptr::copy_nonoverlapping(mbr.as_ptr(), 0x7c00 as *mut u8, SECTOR);
    bios::chainload(drive, 0)
}

/// Legacy BIOS Stage 2 Rust entry point invoked by `stub.S`.
///
/// # Safety
/// Must only be called from `stub.S` after entering 64-bit long mode with 0..4 GiB identity paging.
#[no_mangle]
pub unsafe extern "win64" fn stage2_main(
    boot_drive: u8,
    is_cd: u8,
    boot_lba: u64,
    _bios_call: usize,
) -> ! {
    bios::serial_init_if_qemu();
    let is_cd = is_cd != 0;
    let cd_esp_lba = if is_cd { boot_lba as u32 } else { 0 };
    log!(
        "LUMEN boot x86_64 firmware=BIOS drive=0x{:02x} cd={}",
        boot_drive,
        is_cd
    );

    let (usable, usable_count, memory_mib) = bios::e820_memory_map();
    log!("BIOS e820 regions={} ram={}MiB", usable_count, memory_mib);

    let video = bios::setup_vbe();
    if let Some(v) = video {
        log!(
            "BIOS vbe={}x{} stride={} fb=0x{:x}",
            v.width,
            v.height,
            v.stride,
            v.address
        );
    } else {
        log!("BIOS vbe=unavailable using text mode");
    }

    let mut menu = populate_menu(boot_drive, is_cd, cd_esp_lba);
    log!(
        "BOOT menu firmware=BIOS entries={} default={} timeout={}s",
        menu.count,
        menu.selected,
        menu.timeout_secs
    );

    let ctx = BootContext {
        video,
        usable: &usable[..usable_count],
        memory_mib,
        cd_esp_lba,
    };

    // Zero-timeout fast path (e.g. Lab builds) unless a key is already queued.
    if menu.timeout_secs == 0 && menu.count > 0 && bios::poll_key().is_none() {
        if let Some(entry) = menu.entry(menu.selected) {
            if let Target::LumenBios {
                drive,
                is_cd: entry_cd,
                part_lba,
                flags,
            } = entry.target
            {
                let f = flags | if menu.french_kbd { FLAG_FRENCH_KBD } else { 0 };
                boot_lumen(drive, entry_cd, part_lba, f, &ctx);
            }
        }
        menu.set_error("Failed to boot default Lumen entry.");
    }

    draw_menu(&menu, video);
    let mut last_tick = bios::ticks();

    loop {
        let mut chosen: Option<usize> = None;
        if let Some(key) = bios::poll_key() {
            match menu.on_key(key) {
                MenuAction::Redraw => draw_menu(&menu, video),
                MenuAction::Boot(idx) => chosen = Some(idx),
                MenuAction::Continue => {}
            }
        } else {
            let now = bios::ticks();
            if now.wrapping_sub(last_tick) >= 18 {
                last_tick = now;
                match menu.on_second_tick() {
                    MenuAction::Redraw => draw_menu(&menu, video),
                    MenuAction::Boot(idx) => chosen = Some(idx),
                    MenuAction::Continue => {}
                }
            }
        }

        if let Some(idx) = chosen {
            let Some(entry) = menu.entry(idx) else {
                continue;
            };
            log!("BOOT select index={} title={}", idx, entry.title.as_str());
            match entry.target {
                Target::LumenBios {
                    drive,
                    is_cd: entry_cd,
                    part_lba,
                    flags,
                } => {
                    let f = flags | if menu.french_kbd { FLAG_FRENCH_KBD } else { 0 };
                    boot_lumen(drive, entry_cd, part_lba, f, &ctx);
                    menu.set_error("Could not load or verify Lumen kernel.");
                    draw_menu(&menu, video);
                }
                Target::ChainloadBiosVbr {
                    drive,
                    lba,
                    mbr_entry,
                } => {
                    log!("BOOT chainload bios=0x{:02x}:{}", drive, lba);
                    if !chainload_vbr(drive, lba, mbr_entry) {
                        menu.set_error("Failed to read target partition boot sector.");
                        draw_menu(&menu, video);
                    }
                }
                Target::ChainloadBiosMbr { drive } => {
                    log!("BOOT chainload bios-mbr=0x{:02x}", drive);
                    if !chainload_mbr(drive) {
                        menu.set_error("Failed to read target disk MBR.");
                        draw_menu(&menu, video);
                    }
                }
                Target::Reboot => {
                    log!("BOOT reboot");
                    bios::reboot();
                }
                Target::Shutdown => {
                    log!("POWER shutdown");
                    bios::shutdown();
                }
                _ => {}
            }
        }
    }
}
