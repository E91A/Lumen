#![no_std]
#![no_main]

mod uefi;

use core::{arch::asm, mem::MaybeUninit, ptr::null_mut};
use lumen_boot_common::{
    config::{BootConfig, CustomTarget, FixedStr},
    memory::{self, Descriptor},
    menu::{render_framebuffer, MenuAction, MenuKey, MenuState, Target},
    pe::PeInfo,
    Boot, BootKind, Firmware, Record, Region, Video, BOOT_BANKS, BOOT_MAGIC, EXTRA_BANKS,
    FIXED_PAGES, FLAG_FORCE_LIVE, FLAG_FRENCH_KBD, FLAG_SAFE_VIDEO, MAX_BANKS, PAGE, SECTOR,
    STACK_PAGES,
};
use uefi::{
    chainload_efi, reserve_below_4g, setup_graphics, BootServices, Handle, InputKey, LoadedImage,
    OpenFile, Status, SystemTable, LOADED_IMAGE_GUID, SIMPLE_FS_GUID, UNSUPPORTED,
};

const MAX_VOLUMES: usize = 16;
const MAP_PAGES: usize = 64;
const TARGET_BYTES: usize = 96 * 1024 * 1024;
const MEMORY_KIB: usize = 19 * 1024;
const ARENA_MIB: [usize; 32] = [
    112, 96, 80, 72, 64, 56, 48, 44, 40, 36, 32, 28, 26, 24, 22, 20, 19, 18, 16, 14, 12, 11, 10, 9,
    8, 7, 6, 5, 4, 3, 2, 1,
];

const KNOWN_EFI_OS: &[(&str, &str)] = &[
    ("Windows Boot Manager", r"\EFI\Microsoft\Boot\bootmgfw.efi"),
    ("Ubuntu", r"\EFI\ubuntu\shimx64.efi"),
    ("Ubuntu (GRUB)", r"\EFI\ubuntu\grubx64.efi"),
    ("Fedora", r"\EFI\fedora\shimx64.efi"),
    ("Debian", r"\EFI\debian\shimx64.efi"),
    ("Arch Linux", r"\EFI\arch\grubx64.efi"),
    ("openSUSE", r"\EFI\opensuse\shim.efi"),
    ("Linux (systemd-boot)", r"\EFI\systemd\systemd-bootx64.efi"),
    ("Linux (GRUB)", r"\EFI\GRUB\grubx64.efi"),
    ("Previous OS Bootloader", r"\EFI\BOOT\PREVBOOT.EFI"),
];

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log!("BOOT PANIC {}", info);
    loop {
        unsafe {
            asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}

unsafe fn draw_fb(state: &MenuState, video: Video) {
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
}

unsafe fn poll_key(system: &SystemTable) -> Option<MenuKey> {
    if system.con_in.is_null() {
        return None;
    }
    let mut k = InputKey {
        scan_code: 0,
        unicode_char: 0,
    };
    if ((*system.con_in).read_key_stroke)(system.con_in, &mut k) != 0 {
        return None;
    }
    Some(match (k.scan_code, k.unicode_char) {
        (0x01, _) => MenuKey::Up,
        (0x02, _) => MenuKey::Down,
        (0x0c, _) => MenuKey::F2,
        (0x17, _) => MenuKey::Escape,
        (_, 0x0d | 0x0a) => MenuKey::Enter,
        (_, 0x20) => MenuKey::Space,
        (_, c) if (b'1' as u16..=b'9' as u16).contains(&c) => MenuKey::Digit((c as u8) - b'0'),
        _ => MenuKey::Other,
    })
}

unsafe fn read_record_from_root(root: &OpenFile) -> Option<(Record, bool)> {
    let cfg_file = root
        .open(r"\EFI\LUMEN\LUMEN.CFG")
        .or_else(|| root.open(r"\LUMEN.CFG"))?;
    let mut raw = [MaybeUninit::uninit(); SECTOR];
    let bytes = cfg_file.read_exact(&mut raw)?;
    if !cfg_file.eof() {
        return None;
    }
    let rec = Record::decode(bytes.try_into().ok()?)?;
    let has_lumen_efi = root.open(r"\EFI\LUMEN\LUMEN.EFI").is_some();
    Some((rec, !has_lumen_efi))
}

unsafe fn read_boot_config(root: &OpenFile) -> BootConfig {
    let Some(file) = root
        .open(r"\EFI\LUMEN\BOOT.CFG")
        .or_else(|| root.open(r"\BOOT.CFG"))
    else {
        return BootConfig::default();
    };
    let mut buf = [0u8; 4096];
    let n = file.read_up_to(&mut buf);
    match core::str::from_utf8(&buf[..n]) {
        Ok(text) => BootConfig::parse(text),
        Err(_) => BootConfig::default(),
    }
}

unsafe fn connect_all_controllers(bs: &BootServices) {
    let mut num = 0usize;
    let mut ptr: *mut Handle = null_mut();
    // AllHandles = 0: connect controllers recursively so secondary drives' ESPs mount on fast-boot UEFI.
    if (bs.locate_handle_buffer)(0, core::ptr::null(), core::ptr::null(), &mut num, &mut ptr) == 0
        && !ptr.is_null()
    {
        for i in 0..num {
            let _ = (bs.connect_controller)(*ptr.add(i), core::ptr::null(), core::ptr::null(), 1);
        }
        (bs.free_pool)(ptr.cast());
    }
}

unsafe fn collect_volumes(
    bs: &BootServices,
    boot_device: Handle,
) -> ([Handle; MAX_VOLUMES], usize) {
    connect_all_controllers(bs);
    let mut list = [0usize; MAX_VOLUMES];
    let mut count = 0usize;
    if boot_device != 0 {
        list[0] = boot_device;
        count = 1;
    }
    let mut num = 0usize;
    let mut ptr: *mut Handle = null_mut();
    if (bs.locate_handle_buffer)(
        2,
        &SIMPLE_FS_GUID as *const _,
        core::ptr::null(),
        &mut num,
        &mut ptr,
    ) == 0
        && !ptr.is_null()
    {
        for i in 0..num {
            let h = *ptr.add(i);
            if count < MAX_VOLUMES && !list[..count].contains(&h) {
                list[count] = h;
                count += 1;
            }
        }
        (bs.free_pool)(ptr.cast());
    }
    (list, count)
}

unsafe fn populate_menu(
    bs: &BootServices,
    volumes: &[Handle],
    boot_device: Handle,
) -> (MenuState, bool) {
    let mut primary_rec: Option<(Record, bool)> = None;
    let mut cfg = BootConfig::default();

    if let Some(root) = OpenFile::open_root(bs, boot_device) {
        primary_rec = read_record_from_root(&root);
        cfg = read_boot_config(&root);
    }

    let base_timeout = cfg.timeout.unwrap_or(match primary_rec {
        Some((r, _)) => r.timeout,
        None => 5,
    });
    let mut menu = MenuState::new(Firmware::Uefi, base_timeout);
    if let Some(fr) = cfg.french_kbd {
        menu.french_kbd = fr;
    }

    // 1. Primary Lumen entries on boot device
    if let Some((rec, alt_path)) = primary_rec {
        let (title, detail) = match rec.kind {
            BootKind::Setup => ("Lumen Setup", "Install or try Lumen (UEFI)"),
            BootKind::Installed => ("Lumen", "Installed system (UEFI)"),
            BootKind::Lab => ("Lumen Lab", "Automated verification build"),
        };
        menu.push(
            title,
            detail,
            Target::LumenUefi {
                volume: 0,
                flags: 0,
                alt_path,
            },
        );
        if rec.kind == BootKind::Setup {
            menu.push(
                "Lumen (Try without installing)",
                "Start live desktop directly without modifying disks",
                Target::LumenUefi {
                    volume: 0,
                    flags: FLAG_FORCE_LIVE,
                    alt_path,
                },
            );
        }
        menu.push(
            "Lumen (Safe graphics)",
            "Use UEFI linear framebuffer without GPU acceleration",
            Target::LumenUefi {
                volume: 0,
                flags: FLAG_SAFE_VIDEO,
                alt_path,
            },
        );
    }

    // 2. Discover other Lumen installs and other OSes across all UEFI volumes
    let mut found_other_os = false;
    for (vi, &handle) in volumes.iter().enumerate() {
        let Some(root) = OpenFile::open_root(bs, handle) else {
            continue;
        };
        if vi != 0 {
            if let Some((rec, alt_path)) = read_record_from_root(&root) {
                let title = match rec.kind {
                    BootKind::Installed => "Lumen (Other disk)",
                    BootKind::Setup => "Lumen Setup (Other media)",
                    BootKind::Lab => "Lumen Lab (Other disk)",
                };
                let mut detail = FixedStr::<64>::from_text("UEFI volume ");
                detail.push_u64(vi as u64);
                menu.push(
                    title,
                    detail.as_str(),
                    Target::LumenUefi {
                        volume: vi as u8,
                        flags: 0,
                        alt_path,
                    },
                );
                found_other_os = true;
            }
        }
        let mut matched_known = false;
        for &(label, path) in KNOWN_EFI_OS {
            if root.open(path).is_some() {
                menu.push(
                    label,
                    path,
                    Target::ChainloadUefi {
                        volume: vi as u8,
                        path: FixedStr::from_text(path),
                    },
                );
                matched_known = true;
                found_other_os = true;
            }
        }
        // Fallback: another disk's default \EFI\BOOT\BOOTX64.EFI if it isn't Lumen
        if vi != 0
            && !matched_known
            && read_record_from_root(&root).is_none()
            && root.open(r"\EFI\BOOT\BOOTX64.EFI").is_some()
        {
            let mut detail = FixedStr::<64>::from_text(r"\EFI\BOOT\BOOTX64.EFI (vol ");
            detail.push_u64(vi as u64);
            detail.push_str(")");
            menu.push(
                "External UEFI OS",
                detail.as_str(),
                Target::ChainloadUefi {
                    volume: vi as u8,
                    path: FixedStr::from_text(r"\EFI\BOOT\BOOTX64.EFI"),
                },
            );
            found_other_os = true;
        }
    }

    // 3. Custom BOOT.CFG entries
    for entry in cfg.entries[..cfg.entry_count].iter().flatten() {
        if let CustomTarget::UefiPath(path) = entry.target {
            // Find which volume contains this path
            for (vi, &handle) in volumes.iter().enumerate() {
                if let Some(root) = OpenFile::open_root(bs, handle) {
                    if root.open(path.as_str()).is_some() {
                        menu.push(
                            entry.label.as_str(),
                            path.as_str(),
                            Target::ChainloadUefi {
                                volume: vi as u8,
                                path,
                            },
                        );
                        found_other_os = true;
                        break;
                    }
                }
            }
        }
    }

    // 4. Power entries
    menu.push("Reboot", "Restart computer", Target::Reboot);
    menu.push("Shut down", "Power off computer", Target::Shutdown);

    if let Some(def) = cfg.default_entry {
        menu.set_default(def);
    }
    (menu, found_other_os)
}

unsafe fn collect_memory(boot: &mut Boot, map: usize, length: usize, step: usize) {
    let count = length / step;
    let descriptors = (0..count).map(|i| {
        let entry = (map + i * step) as *const u64;
        Descriptor {
            kind: entry.cast::<u32>().read(),
            base: entry.add(1).read() as usize,
            pages: entry.add(3).read() as usize,
            attributes: entry.add(4).read(),
        }
    });
    let total = descriptors
        .clone()
        .filter(|d| matches!(d.kind, 1..=7 | 9 | 10))
        .fold(0usize, |n, d| n.saturating_add(d.pages));
    boot.memory_mib = total.saturating_add(128) / 256;

    let reserved = boot.banks.iter().map(|r| r.bytes).sum::<usize>();
    let budget = TARGET_BYTES.saturating_sub(reserved);
    if budget == 0 {
        return;
    }
    let mut protected = [Region::default(); BOOT_BANKS + 3];
    protected[..BOOT_BANKS].copy_from_slice(&boot.banks[..BOOT_BANKS]);
    protected[BOOT_BANKS] = Region {
        base: boot.image,
        bytes: boot.image_bytes.next_multiple_of(PAGE),
    };
    protected[BOOT_BANKS + 1] = Region {
        base: map,
        bytes: FIXED_PAGES * PAGE,
    };
    let video = boot.video;
    let scanout = (video.stride * video.height).max(1920 * 1080) * video.format.bytes();
    protected[BOOT_BANKS + 2] = Region {
        base: video.address,
        bytes: scanout,
    };
    if let Some(extra) = memory::reusable::<EXTRA_BANKS>(descriptors, &protected, budget) {
        boot.banks[BOOT_BANKS..].copy_from_slice(&extra);
    }
}

unsafe fn boot_lumen(
    image: Handle,
    system: &SystemTable,
    vol_handle: Handle,
    video: Video,
    flags: u32,
    alt_path: bool,
) {
    let bs = &*system.boot;
    let Some(root) = OpenFile::open_root(bs, vol_handle) else {
        return;
    };
    let Some((record, _)) = read_record_from_root(&root) else {
        return;
    };
    let kernel_path = if alt_path {
        r"\EFI\BOOT\BOOTX64.EFI"
    } else {
        r"\EFI\LUMEN\LUMEN.EFI"
    };

    // Peek PE header first so we allocate exact kernel image_size without double-allocating 12 MiB.
    let Some(header_file) = root.open(kernel_path) else {
        return;
    };
    let mut hdr_buf = [0u8; PAGE];
    let got = header_file.read_up_to(&mut hdr_buf);
    drop(header_file);
    if got < 0x100 {
        return;
    }
    let pe_off =
        u32::from_le_bytes([hdr_buf[0x3c], hdr_buf[0x3d], hdr_buf[0x3e], hdr_buf[0x3f]]) as usize;
    if pe_off + 24 + 64 > got || &hdr_buf[pe_off..pe_off + 4] != b"PE\0\0" {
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

    // Reserve loaded kernel image pages, fixed stack/boot pages, and physical arena banks.
    let Some(image_base) = reserve_below_4g(bs, 1, image_size / PAGE) else {
        return;
    };
    let Some(map) = reserve_below_4g(bs, 2, FIXED_PAGES) else {
        let _ = (bs.free_pages)(image_base, image_size / PAGE);
        return;
    };
    let stack = map + PAGE;

    let loaded_bytes = image_size.min(48 * 1024 * 1024);
    let extra = loaded_bytes.saturating_sub(16 * 1024 * 1024).div_ceil(PAGE);
    let mut banks = [Region::default(); MAX_BANKS];
    let mut total = 0usize;
    let target = 76 * 1024 * 1024 + extra * PAGE;
    for (i, bank) in banks[..BOOT_BANKS].iter_mut().enumerate() {
        let more = if i == 0 { extra } else { 0 };
        let Some(region) = ARENA_MIB.into_iter().find_map(|mib| {
            let pages = mib * 1024 * 1024 / PAGE + more;
            if i != 0 && pages * PAGE > target - total {
                return None;
            }
            reserve_below_4g(bs, 2, pages).map(|base| Region {
                base,
                bytes: pages * PAGE,
            })
        }) else {
            break;
        };
        total += region.bytes;
        *bank = region;
        if total >= target {
            break;
        }
    }
    let free_all = |bs: &BootServices, banks: &[Region; MAX_BANKS]| {
        for b in banks.iter().filter(|b| b.bytes != 0) {
            let _ = (bs.free_pages)(b.base, b.bytes / PAGE);
        }
        let _ = (bs.free_pages)(map, FIXED_PAGES);
        let _ = (bs.free_pages)(image_base, image_size / PAGE);
    };
    log!(
        "UEFI page pool={}KiB banks={}",
        total / 1024,
        banks.iter().filter(|b| b.bytes != 0).count()
    );

    // Read kernel raw file directly into a reserved bank (tail if pinned for Setup, head otherwise).
    let file_size_aligned = record.bytes.next_multiple_of(PAGE);
    let Some((source_bank, source_region)) = banks
        .iter()
        .enumerate()
        .filter(|(_, r)| r.bytes >= file_size_aligned)
        .min_by_key(|(_, r)| r.bytes)
        .map(|(i, r)| (i, *r))
    else {
        free_all(bs, &banks);
        return;
    };
    let can_unlock = banks.iter().any(|b| b.bytes >= MEMORY_KIB * 1024);
    let pinned = record.kind == BootKind::Setup && can_unlock;
    let offset = if pinned {
        source_region.bytes - file_size_aligned
    } else {
        0
    };
    let raw_ptr = (source_region.base + offset) as *mut MaybeUninit<u8>;
    let raw_slice = core::slice::from_raw_parts_mut(raw_ptr, record.bytes);

    let Some(kernel_file) = root.open(kernel_path) else {
        free_all(bs, &banks);
        return;
    };
    let Some(raw_bytes) = kernel_file.read_exact(raw_slice) else {
        free_all(bs, &banks);
        return;
    };
    if !kernel_file.eof() || !record.matches(raw_bytes) {
        log!("BOOT record or EFI checksum failure");
        free_all(bs, &banks);
        return;
    }
    drop(kernel_file);
    drop(root);

    let Some(pe) = PeInfo::parse(raw_bytes) else {
        free_all(bs, &banks);
        return;
    };
    if pe.image_size != image_size {
        free_all(bs, &banks);
        return;
    }
    let dst = core::slice::from_raw_parts_mut(image_base as *mut u8, image_size);
    let Some(loaded) = pe.load_into(raw_bytes, dst, image_base) else {
        free_all(bs, &banks);
        return;
    };

    let source_bytes = if pinned { record.bytes } else { 0 };
    if record.kind == BootKind::Setup && source_bytes == 0 {
        log!("UEFI live-only boot, image verified and released");
    }

    let pixel_bytes = if total >= 36 * 1024 * 1024 { 8 } else { 4 };
    let frame = (video.width * video.height * 4).next_multiple_of(PAGE);
    let largest = banks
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
        free_all(bs, &banks);
        return;
    }

    log!("UEFI mode={:?} verified=true", record.kind);
    log!(
        "UEFI bytes={} video={}x{} stride={}",
        loaded.image_size,
        video.width,
        video.height,
        video.stride
    );

    let mut boot = Boot {
        magic: BOOT_MAGIC,
        firmware: Firmware::Uefi,
        _pad0: [0; 3],
        flags,
        image: loaded.base,
        image_bytes: loaded.image_size,
        banks,
        source_bank,
        stack,
        video,
        memory_mib: 0,
        record,
        source_bytes,
    };

    for _ in 0..4 {
        let (mut length, mut key, mut step, mut version) = (MAP_PAGES * PAGE, 0, 0, 0);
        if (bs.get_memory_map)(&mut length, map, &mut key, &mut step, &mut version) != 0
            || step < 40
            || !step.is_multiple_of(8)
            || length > MAP_PAGES * PAGE
            || !length.is_multiple_of(step)
        {
            break;
        }
        if (bs.exit_boot_services)(image, key) == 0 {
            asm!("cli", options(nostack, nomem));
            if version == 1 {
                collect_memory(&mut boot, map, length, step);
            }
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
    }
    free_all(bs, &banks);
}

/// UEFI application entry point invoked by firmware.
///
/// # Safety
/// Must only be called by UEFI firmware with a valid image handle and `SystemTable` pointer.
#[no_mangle]
pub unsafe extern "efiapi" fn efi_main(image: Handle, system: *const SystemTable) -> Status {
    uefi::serial_init_if_qemu();
    let extended = core::arch::x86_64::__cpuid(0x80000000).eax;
    if extended < 0x80000001 || core::arch::x86_64::__cpuid(0x80000001).edx & (1 << 20) == 0 {
        return UNSUPPORTED;
    }
    let Some(sys) = system.as_ref() else {
        return UNSUPPORTED;
    };
    let Some(bs) = sys.boot.as_ref() else {
        return UNSUPPORTED;
    };
    let _ = (bs.set_watchdog_timer)(0, 0, 0, core::ptr::null());

    let mut raw = null_mut();
    if (bs.handle_protocol)(image, &LOADED_IMAGE_GUID, &mut raw) != 0 || raw.is_null() {
        return UNSUPPORTED;
    }
    let boot_device = (*raw.cast::<LoadedImage>()).device;

    log!("LUMEN boot x86_64 firmware=UEFI");
    let Some(video) = setup_graphics(bs) else {
        log!("BOOT failed: check RAM and UEFI graphics modes");
        return UNSUPPORTED;
    };

    let (volumes, vol_count) = collect_volumes(bs, boot_device);
    let (mut menu, _) = populate_menu(bs, &volumes[..vol_count], boot_device);
    log!(
        "BOOT menu firmware=UEFI entries={} default={} timeout={}s",
        menu.count,
        menu.selected,
        menu.timeout_secs
    );

    // Zero-timeout fast path (e.g. Lab builds): boot immediately unless user holds a key.
    if menu.timeout_secs == 0 && menu.count > 0 && poll_key(sys).is_none() {
        if let Some(entry) = menu.entry(menu.selected) {
            if let Target::LumenUefi {
                volume,
                flags,
                alt_path,
            } = entry.target
            {
                let f = flags | if menu.french_kbd { FLAG_FRENCH_KBD } else { 0 };
                boot_lumen(image, sys, volumes[volume as usize], video, f, alt_path);
            }
        }
        menu.set_error("Failed to boot default Lumen entry.");
    }

    draw_fb(&menu, video);
    let mut ticks_in_sec = 0u32;

    loop {
        let mut chosen: Option<usize> = None;
        if let Some(key) = poll_key(sys) {
            match menu.on_key(key) {
                MenuAction::Redraw => draw_fb(&menu, video),
                MenuAction::Boot(idx) => chosen = Some(idx),
                MenuAction::Continue => {}
            }
        } else {
            let _ = (bs.stall)(20_000); // 20 ms
            ticks_in_sec += 1;
            if ticks_in_sec >= 50 {
                ticks_in_sec = 0;
                match menu.on_second_tick() {
                    MenuAction::Redraw => draw_fb(&menu, video),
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
                Target::LumenUefi {
                    volume,
                    flags,
                    alt_path,
                } => {
                    let f = flags | if menu.french_kbd { FLAG_FRENCH_KBD } else { 0 };
                    boot_lumen(image, sys, volumes[volume as usize], video, f, alt_path);
                    menu.set_error("Could not load or verify Lumen kernel.");
                    draw_fb(&menu, video);
                }
                Target::ChainloadUefi { volume, path } => {
                    log!("BOOT chainload uefi={}", path.as_str());
                    if !chainload_efi(bs, image, volumes[volume as usize], path.as_str()) {
                        menu.set_error("Chainload failed or returned to boot manager.");
                    } else {
                        menu.set_error("Boot entry returned to Lumen Boot Manager.");
                    }
                    let _ = setup_graphics(bs);
                    draw_fb(&menu, video);
                }
                Target::Reboot => {
                    log!("BOOT reboot");
                    if let Some(rt) = sys.runtime.as_ref() {
                        (rt.reset_system)(0, 0, 0, core::ptr::null());
                    }
                }
                Target::Shutdown => {
                    log!("POWER shutdown");
                    uefi::qemu_power_off();
                    if let Some(rt) = sys.runtime.as_ref() {
                        (rt.reset_system)(2, 0, 0, core::ptr::null());
                    }
                }
                _ => {}
            }
        }
    }
}
