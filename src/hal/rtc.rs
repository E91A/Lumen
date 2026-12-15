use super::io::{read, write};
use crate::arch::timer;
use lumen::{
    desktop::Clock,
    devices::rtc::{self, Reading},
};

fn reg(index: u8) -> u8 {
    write(0x70, index);
    read(0x71)
}

fn snapshot() -> Option<Reading> {
    let start = timer::ticks();
    let mut retries = 0;
    rtc::snapshot(reg, || {
        retries += 1;
        if retries >= 4096 || timer::ticks().wrapping_sub(start) >= 2 {
            return false;
        }
        for _ in 0..64 {
            core::hint::spin_loop();
        }
        true
    })
}

pub fn sample() -> Option<Clock> {
    snapshot()?.clock()
}

pub fn utc() -> Option<u64> {
    snapshot()?.utc()
}
