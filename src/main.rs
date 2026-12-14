#![no_std]
#![no_main]

mod arch;
#[cfg(feature = "diagnostics")]
mod diagnostics;
mod hal;
mod process;
mod session;
use hal::{io, uefi::Boot};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    unsafe {
        core::arch::asm!("cli", options(nostack, nomem));
    }
    log!("KERNEL PANIC {}", info);
    io::stop()
}

extern "win64" fn kernel(boot: &'static Boot) -> ! {
    log!("KERNEL exit_boot_services=ok ram={}MiB", boot.memory_mib);
    let mut arena = unsafe { hal::arena::Arena::from_boot(boot) };
    arch::init(&mut arena);
    let bus = hal::pci::Bus::discover();

    let driver = hal::graphics::Driver::bind(boot.video, bus.display);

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
