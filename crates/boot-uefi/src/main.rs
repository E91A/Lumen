#![no_std]
#![no_main]

mod discovery;
mod files;
mod graphics;
mod handoff;
mod input;
mod kernel;
mod serial;
mod uefi;

use core::{arch::asm, ptr::null_mut};
use discovery::Origin;
use files::{OpenFile, FALLBACK_PATH, KERNEL_PATH};
use lumen_boot_common::{
    menu::{MenuAction, MenuState, Target},
    Record, FLAG_FRENCH_KBD,
};
use uefi::{
    BootServices, Handle, LoadedImage, Status, SystemTable, LOADED_IMAGE_GUID, UNSUPPORTED,
};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log!("BOOT PANIC {}", info);
    loop {
        unsafe {
            asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}

fn trace_menu(menu: &MenuState) {
    log!(
        "BOOT menu firmware=UEFI entries={} default={} timeout={}s",
        menu.count,
        menu.selected,
        menu.timeout_secs
    );
}

fn keyboard_flags(menu: &MenuState) -> u32 {
    if menu.french_kbd {
        FLAG_FRENCH_KBD
    } else {
        0
    }
}

unsafe fn open_kernel(
    bs: &BootServices,
    device: Handle,
    alt_path: bool,
) -> Option<(Record, OpenFile)> {
    let root = OpenFile::open_root(bs, device)?;
    let path = if alt_path { FALLBACK_PATH } else { KERNEL_PATH };
    Some((root.record()?, root.open(path)?))
}

#[no_mangle]
unsafe extern "efiapi" fn efi_main(image: Handle, system: *const SystemTable) -> Status {
    serial::serial_init_if_qemu();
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
    let Some(mut video) = graphics::setup(bs) else {
        log!("BOOT failed: check RAM and UEFI graphics modes");
        return UNSUPPORTED;
    };

    let mut origin = Origin::read(bs, boot_device);
    let mut menu = origin.menu();
    let pending = if menu.timeout_secs == 0 {
        input::poll_key(sys)
    } else {
        None
    };
    let immediate = menu.timeout_secs == 0 && pending.is_none();
    if immediate {
        if let Some((index, flags)) = origin.local_default(&menu) {
            menu.set_default(index);
            trace_menu(&menu);
            kernel::boot(
                bs,
                image,
                video,
                flags | keyboard_flags(&menu),
                origin.take_kernel(),
            );
            menu.set_error("Failed to boot default Lumen entry.");
        }
    }

    let volumes = origin.discover(bs, &mut menu);
    trace_menu(&menu);
    let automatic = immediate
        && menu.error.is_empty()
        && matches!(
            menu.entry(menu.selected).map(|e| e.target),
            Some(Target::LumenUefi { .. })
        );
    let mut selection = if automatic {
        Some(menu.selected)
    } else {
        pending.and_then(|key| match menu.on_key(key) {
            MenuAction::Boot(index) => Some(index),
            _ => None,
        })
    };
    loop {
        let index = selection
            .take()
            .unwrap_or_else(|| input::select(bs, sys, &mut menu, video));
        let Some(entry) = menu.entry(index) else {
            continue;
        };
        log!("BOOT select index={} title={}", index, entry.title.as_str());
        match entry.target {
            Target::LumenUefi {
                volume,
                flags,
                alt_path,
            } => {
                let source = open_kernel(bs, volumes[volume as usize], alt_path);
                kernel::boot(bs, image, video, flags | keyboard_flags(&menu), source);
                menu.set_error("Could not load or verify Lumen kernel.");
            }
            Target::ChainloadUefi { volume, path } => {
                log!("BOOT chainload uefi={}", path.as_str());
                if files::chainload_efi(bs, image, volumes[volume as usize], path.as_str()) {
                    menu.set_error("Boot entry returned to Lumen Boot Manager.");
                } else {
                    menu.set_error("Chainload failed or returned to boot manager.");
                }
                let Some(restored) = graphics::setup(bs) else {
                    return UNSUPPORTED;
                };
                video = restored;
            }
            Target::Reboot => {
                log!("BOOT reboot");
                if let Some(rt) = sys.runtime.as_ref() {
                    (rt.reset_system)(0, 0, 0, core::ptr::null());
                }
            }
            Target::Shutdown => {
                log!("POWER shutdown");
                serial::qemu_power_off();
                if let Some(rt) = sys.runtime.as_ref() {
                    (rt.reset_system)(2, 0, 0, core::ptr::null());
                }
            }
            _ => {}
        }
    }
}
