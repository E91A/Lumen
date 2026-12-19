#![cfg_attr(not(test), no_std, no_main)]

mod bios;
mod catalog;
mod disk;
mod loader;

use catalog::Catalog;
use disk::BiosDisk;
use loader::{boot_lumen, BootContext};
use lumen_boot_common::{
    disk::BlockRead,
    menu::{render_text_grid, FramebufferMenu, MenuAction, MenuState, Target},
    Video, FLAG_FRENCH_KBD, SECTOR,
};

#[cfg(not(test))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log!("BIOS BOOT PANIC {}", info);
    loop {
        unsafe {
            core::arch::asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}

unsafe fn draw_menu(renderer: &mut FramebufferMenu, state: &MenuState, video: Option<Video>) {
    if let Some(video) = video {
        renderer.draw(state, video);
    } else {
        let mut grid = [[b' '; 80]; 25];
        render_text_grid(state, &mut grid);
        let selected = (state.count > 0).then_some(4 + state.selected.min(13));
        bios::render_vga_text(&grid, selected);
    }
}

unsafe fn chainload(drive: u8, lba: u64, partition: Option<[u8; 16]>) {
    let mut disk = BiosDisk::new(drive, None);
    let mut sector = [0; SECTOR];
    if !disk.read_sectors(lba, &mut sector) || sector[510..] != [0x55, 0xaa] {
        return;
    }
    let si = if let Some(entry) = partition {
        core::ptr::copy_nonoverlapping(entry.as_ptr(), 0x07be as *mut u8, entry.len());
        0x07be
    } else {
        0
    };
    core::ptr::copy_nonoverlapping(sector.as_ptr(), 0x7c00 as *mut u8, SECTOR);
    bios::chainload(drive, si)
}

unsafe fn select(catalog: &Catalog, idx: usize, ctx: &BootContext<'_>) -> &'static str {
    let Some(entry) = catalog.menu.entry(idx) else {
        return "Invalid menu selection.";
    };
    log!("BOOT select index={} title={}", idx, entry.title.as_str());
    match entry.target {
        Target::LumenBios { flags, .. } => {
            if let Some(volume) = catalog.volumes[idx] {
                let keyboard = if catalog.menu.french_kbd {
                    FLAG_FRENCH_KBD
                } else {
                    0
                };
                boot_lumen(volume, flags | keyboard, ctx);
            }
            "Could not load or verify Lumen kernel."
        }
        Target::ChainloadBiosVbr {
            drive,
            lba,
            mbr_entry,
        } => {
            log!("BOOT chainload bios=0x{:02x}:{}", drive, lba);
            chainload(drive, lba, Some(mbr_entry));
            "Failed to read target partition boot sector."
        }
        Target::ChainloadBiosMbr { drive } => {
            log!("BOOT chainload bios-mbr=0x{:02x}", drive);
            chainload(drive, 0, None);
            "Failed to read target disk MBR."
        }
        Target::Reboot => {
            log!("BOOT reboot");
            bios::reboot();
        }
        Target::Shutdown => {
            log!("POWER shutdown");
            bios::shutdown();
        }
        _ => "This option requires UEFI.",
    }
}

#[no_mangle]
unsafe extern "win64" fn stage2_main(
    boot_drive: u8,
    is_cd: u8,
    boot_lba: u64,
    _bios_call: usize,
) -> ! {
    bios::serial_init_if_qemu();
    let is_cd = is_cd != 0;
    let disk = BiosDisk::new(boot_drive, is_cd.then_some(boot_lba as u32));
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

    let ctx = BootContext {
        video,
        usable: &usable[..usable_count],
        memory_mib,
    };
    let mut catalog = Catalog::discover(disk);
    let fast = catalog.can_boot_primary() && !bios::key_pending(false);
    if !fast {
        catalog.complete();
    }

    let menu = &catalog.menu;
    log!(
        "BOOT menu firmware=BIOS entries={} default={} timeout={}s",
        menu.count,
        menu.selected,
        menu.timeout_secs
    );

    if fast {
        let error = select(&catalog, menu.selected, &ctx);
        catalog.complete();
        catalog.menu.set_error(error);
    }

    let mut renderer = FramebufferMenu::default();
    draw_menu(&mut renderer, &catalog.menu, video);
    let mut last_tick = bios::ticks();

    loop {
        let action = if !catalog.menu.countdown_active || bios::key_pending(true) {
            let key = bios::read_key();
            catalog.menu.on_key(key)
        } else {
            let now = bios::ticks();
            if now.wrapping_sub(last_tick) < 18 {
                continue;
            }
            last_tick = now;
            catalog.menu.on_second_tick()
        };

        match action {
            MenuAction::Continue => continue,
            MenuAction::Redraw => {}
            MenuAction::Boot(index) => {
                let error = select(&catalog, index, &ctx);
                catalog.menu.set_error(error);
                renderer = FramebufferMenu::default();
            }
        }
        draw_menu(&mut renderer, &catalog.menu, video);
    }
}
