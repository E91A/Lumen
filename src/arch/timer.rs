use crate::hal::io::write;
use core::sync::atomic::{AtomicU64, Ordering};

pub const HZ: u64 = 100;
#[no_mangle]
static LUMEN_TICKS: AtomicU64 = AtomicU64::new(0);

pub fn ticks() -> u64 {
    LUMEN_TICKS.load(Ordering::Relaxed)
}

pub(super) fn init() {
    for (port, data) in [
        (0x20, 0x11),
        (0xa0, 0x11),
        (0x21, 32),
        (0xa1, 40),
        (0x21, 4),
        (0xa1, 2),
        (0x21, 1),
        (0xa1, 1),
        (0x21, 0xfe),
        (0xa1, 0xff),
    ] {
        write(port, data);
    }
    let reload = (1_193_182 / HZ) as u16;
    write(0x43, 0x34);
    write(0x40, reload as u8);
    write(0x40, (reload >> 8) as u8);
}
