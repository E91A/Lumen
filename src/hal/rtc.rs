use super::io::{read, write};
use lumen::desktop::Clock;

fn reg(index: u8) -> u8 {
    write(0x70, index);
    read(0x71)
}

struct Snapshot {
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
}

fn snapshot() -> Option<Snapshot> {
    for _ in 0..16 {
        if reg(10) & 0x80 != 0 {
            continue;
        }
        let second = reg(0);
        let flags = reg(11);
        let convert = |b: u8| {
            if flags & 4 != 0 {
                return Some(b);
            }
            if b & 15 > 9 || b >> 4 > 9 {
                return None;
            }
            Some((b >> 4) * 10 + (b & 15))
        };
        let minute = convert(reg(2))?;
        let raw_hour = reg(4);
        let mut hour = convert(raw_hour & 0x7f)?;
        if flags & 2 == 0 {
            if !(1..=12).contains(&hour) {
                return None;
            }
            hour = hour % 12 + if raw_hour & 0x80 != 0 { 12 } else { 0 };
        }
        let day = convert(reg(7))?;
        let month = convert(reg(8))?;
        let year = 2000 + u16::from(convert(reg(9))?);
        if reg(10) & 0x80 == 0 && reg(0) == second {
            return Some(Snapshot {
                year,
                month,
                day,
                hour,
                minute,
                second: convert(second)?,
            });
        }
    }
    None
}

pub fn sample() -> Option<Clock> {
    let s = snapshot()?;
    Clock::from_local(s.year, s.month, s.day, s.hour, s.minute)
}

pub fn utc() -> Option<u64> {
    let s = snapshot()?;
    Clock::unix_seconds(s.year, s.month, s.day, s.hour, s.minute, s.second)
}
