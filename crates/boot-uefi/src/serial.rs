use core::{
    arch::asm,
    fmt::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
};

static EMULATED: AtomicBool = AtomicBool::new(false);

fn inb(port: u16) -> u8 {
    let v: u8;
    unsafe {
        asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack, preserves_flags));
    }
    v
}

fn outb(port: u16, v: u8) {
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags));
    }
}

fn outw(port: u16, v: u16) {
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags));
    }
}

pub fn serial_init_if_qemu() {
    let hypervisor = core::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
    if !hypervisor {
        return;
    }
    outw(0x510, 0);
    if [inb(0x511), inb(0x511), inb(0x511), inb(0x511)] != *b"QEMU" {
        return;
    }
    EMULATED.store(true, Ordering::Relaxed);
    for (offset, value) in [
        (1u16, 0u8),
        (3, 0x80),
        (0, 1),
        (1, 0),
        (3, 3),
        (2, 0xc7),
        (4, 0x0b),
    ] {
        outb(0x3f8 + offset, value);
    }
}

struct Serial;

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for b in text.bytes() {
            for _ in 0..65536 {
                if inb(0x3f8 + 5) & 32 != 0 {
                    break;
                }
            }
            outb(0x3f8, b);
        }
        Ok(())
    }
}

pub fn log_fmt(args: fmt::Arguments<'_>) {
    if !EMULATED.load(Ordering::Relaxed) {
        return;
    }
    let _ = Serial.write_fmt(args);
    let _ = Serial.write_str("\r\n");
}

pub fn qemu_power_off() {
    if EMULATED.load(Ordering::Relaxed) {
        outw(0x604, 0x2000);
        outw(0xb004, 0x2000);
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::serial::log_fmt(core::format_args!($($arg)*)) };
}
