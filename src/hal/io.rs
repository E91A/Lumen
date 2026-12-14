use core::sync::atomic::{AtomicBool, Ordering};
static EMULATED: AtomicBool = AtomicBool::new(false);

pub fn emulated() -> bool {
    EMULATED.load(Ordering::Relaxed)
}

use core::{
    arch::asm,
    fmt::{self, Write},
};

#[inline]
pub fn read(port: u16) -> u8 {
    let v: u8;
    unsafe {
        asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack, preserves_flags));
    }
    v
}

#[inline]
pub fn write(port: u16, v: u8) {
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags));
    }
}

pub fn read16(port: u16) -> u16 {
    let value: u16;
    unsafe {
        asm!("in ax, dx", in("dx") port, out("ax") value, options(nomem,nostack,preserves_flags));
    }
    value
}

pub fn write16(port: u16, v: u16) {
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags));
    }
}

pub fn read32(port: u16) -> u32 {
    let value: u32;

    unsafe {
        asm!("in eax, dx", in("dx") port, out("eax") value, options(nomem,nostack,preserves_flags));
    }
    value
}

pub fn write32(port: u16, value: u32) {
    unsafe {
        asm!("out dx, eax", in("dx") port, in("eax") value, options(nomem,nostack,preserves_flags));
    }
}

pub fn in_qemu() -> bool {
    let hypervisor = core::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
    if !hypervisor {
        return false;
    }
    write16(0x510, 0);
    [read(0x511), read(0x511), read(0x511), read(0x511)] == *b"QEMU"
}

const COM: u16 = 0x3f8;

pub fn serial_init() {
    EMULATED.store(true, Ordering::Relaxed);
    for (offset, value) in [
        (1, 0),
        (3, 0x80),
        (0, 1),
        (1, 0),
        (3, 3),
        (2, 0xc7),
        (4, 0x0b),
    ] {
        write(COM + offset, value);
    }
}

struct Serial;

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for b in text.bytes() {
            for _ in 0..65536 {
                if read(COM + 5) & 32 != 0 {
                    break;
                }
            }
            write(COM, b);
        }
        Ok(())
    }
}

pub fn log(args: fmt::Arguments<'_>) {
    if !emulated() {
        return;
    }
    let _ = Serial.write_fmt(args);
    let _ = Serial.write_str("\r\n");
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::hal::io::log(core::format_args!($($arg)*)) };
}

pub fn stop() -> ! {
    loop {
        unsafe {
            asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}

pub fn power_off() -> ! {
    if emulated() {
        write16(0x604, 0x2000);
        write16(0xb004, 0x2000);
    }
    stop()
}
