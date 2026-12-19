#![no_std]
#![no_main]

mod arch;
#[cfg(feature = "diagnostics")]
mod diagnostics;
mod hal;
mod process;
mod session;
use hal::{
    io,
    uefi::{Boot, KernelHeader, ABI_VERSION, BOOT_MAGIC, FLAG_SAFE_VIDEO, KERNEL_MAGIC},
};

#[used]
#[link_section = ".lumen"]
static KERNEL_HEADER: KernelHeader = KernelHeader {
    magic: KERNEL_MAGIC,
    abi_version: ABI_VERSION,
    boot_size: core::mem::size_of::<Boot>() as u32,
    entry: lumen_boot_entry,
};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    unsafe {
        core::arch::asm!("cli", options(nostack, nomem));
    }
    log!("KERNEL PANIC {}", info);
    io::stop()
}

/// Unified entry point invoked by both the UEFI Boot Manager and Legacy BIOS Stage 2.
///
/// # Safety
/// Must be called in 64-bit long mode with interrupts disabled, a valid identity-mapped stack,
/// and a `'static` `Boot` structure populated by the bootloader.
#[no_mangle]
pub unsafe extern "win64" fn lumen_boot_entry(boot: &'static Boot) -> ! {
    if io::in_qemu() {
        io::serial_init();
    }
    assert_eq!(boot.magic, BOOT_MAGIC, "invalid boot handoff magic");
    kernel(boot)
}

extern "win64" fn kernel(boot: &'static Boot) -> ! {
    log!(
        "KERNEL firmware={:?} exit_boot_services=ok ram={}MiB flags=0x{:x}",
        boot.firmware,
        boot.memory_mib,
        boot.flags
    );
    let mut arena = unsafe { hal::arena::Arena::from_boot(boot) };
    arch::init();
    let bus = hal::pci::Bus::discover();

    let driver =
        hal::graphics::Driver::bind(boot.video, bus.display, boot.has_flag(FLAG_SAFE_VIDEO));

    let maps = unsafe { arch::paging::KernelMap::install(boot, &mut arena, &driver, &bus) };
    log!("KERNEL tables={} WP=1 NX=1", maps.table_pages);
    arch::idle();
    log!("KERNEL timer={}", arch::timer::ticks());
    let process = process::Process::dormant(&mut arena);
    #[cfg(feature = "diagnostics")]
    let process = {
        let mut checked = process;
        assert!(checked.attach(&mut arena));
        diagnostics::run(&mut checked, &maps, &mut arena);
        checked.reclaim(&mut arena);
        checked
    };
    session::run(boot, arena, maps, process, bus, driver)
}
