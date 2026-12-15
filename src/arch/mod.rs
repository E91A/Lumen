mod descriptors;
mod frame;
pub mod paging;
pub mod timer;

use crate::hal::arena::Arena;
use core::arch::asm;
pub use frame::Frame;

pub fn init(arena: &mut Arena) {
    unsafe {
        let mut cr0: u64;
        let mut cr4: u64;
        asm!("mov {}, cr0",out(reg) cr0);
        asm!("mov {}, cr4",out(reg) cr4);

        cr0 = (cr0 | (1 << 16) | (1 << 5) | 2) & !0xc;

        cr4 = (cr4 | (3 << 9)) & !((1 << 18) | (1 << 16) | (1 << 7));
        asm!("mov cr0, {}", "mov cr4, {}", "fninit", in(reg) cr0, in(reg) cr4);
        assert!(
            core::arch::x86_64::__cpuid(0x8000_0001).edx & (1 << 20) != 0,
            "NX required"
        );
        let efer = read_msr(0xc000_0080);

        write_msr(0xc000_0080, (efer | (1 << 11)) & !1);
        write_msr(0x174, 0);
        descriptors::install(arena);
        timer::init();
    }
}

unsafe fn read_msr(reg: u32) -> u64 {
    let (low, high): (u32, u32);
    asm!("rdmsr",in("ecx")reg,out("eax")low,out("edx")high,options(nostack));
    (high as u64) << 32 | low as u64
}

unsafe fn write_msr(reg: u32, value: u64) {
    asm!("wrmsr",in("ecx")reg,in("eax")value as u32,in("edx")(value>>32) as u32,options(nostack));
}

pub fn idle() {
    unsafe {
        asm!("sti", "hlt", options(nostack));
    }
}

pub fn enable_timer() {
    unsafe {
        asm!("sti", options(nostack));
    }
}

pub fn disable_timer() {
    unsafe {
        asm!("cli", options(nostack));
    }
}

pub fn fault_address() -> u64 {
    let cr2: u64;
    unsafe {
        asm!("mov {}, cr2",out(reg) cr2, options(nomem, nostack));
    }
    cr2
}
