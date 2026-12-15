use crate::desktop::Clock;

#[derive(Debug, PartialEq, Eq)]
pub struct Reading {
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
}

impl Reading {
    pub fn clock(&self) -> Option<Clock> {
        Clock::from_local(self.year, self.month, self.day, self.hour, self.minute)
    }

    pub fn utc(&self) -> Option<u64> {
        Clock::unix_seconds(
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
        )
    }

    fn decode(flags: u8, values: [u8; 6]) -> Option<Self> {
        let [year, month, day, hour, minute, second] = values;
        let number = |raw: u8| {
            if flags & 4 != 0 {
                return Some(raw);
            }
            if raw & 15 > 9 || raw >> 4 > 9 {
                return None;
            }
            Some((raw >> 4) * 10 + (raw & 15))
        };
        let hour = if flags & 2 == 0 {
            let h = number(hour & 0x7f)?;
            if !(1..=12).contains(&h) {
                return None;
            }
            h % 12 + if hour & 0x80 != 0 { 12 } else { 0 }
        } else {
            number(hour)?
        };
        let second = number(second)?;
        if second > 59 {
            return None;
        }
        Some(Self {
            year: 2000 + u16::from(number(year)?),
            month: number(month)?,
            day: number(day)?,
            hour,
            minute: number(minute)?,
            second,
        })
    }
}

pub fn snapshot(mut reg: impl FnMut(u8) -> u8, mut retry: impl FnMut() -> bool) -> Option<Reading> {
    loop {
        let second = reg(0);
        if reg(10) & 0x80 == 0 && reg(0) == second {
            let flags = reg(11);
            if flags & 0x80 != 0 {
                return None;
            }
            let values = [reg(9), reg(8), reg(7), reg(4), reg(2), second];
            if reg(10) & 0x80 == 0 && reg(0) == second && reg(11) == flags {
                return Reading::decode(flags, values);
            }
        }
        if !retry() {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registers(index: u8) -> u8 {
        match index {
            0 => 0x58,
            2 => 0x59,
            4 => 0x23,
            7 => 0x31,
            8 => 0x12,
            9 => 0x26,
            10 => 0,
            11 => 2,
            _ => unreachable!(),
        }
    }

    #[test]
    fn waits_across_more_than_sixteen_busy_reads() {
        let mut busy = 65;
        let mut retries = 0;
        let after = snapshot(
            |index| {
                if index == 10 && busy > 0 {
                    busy -= 1;
                    128
                } else {
                    registers(index)
                }
            },
            || {
                retries += 1;
                retries <= 65
            },
        )
        .unwrap();
        assert_eq!(retries, 65);
        assert_eq!(after.utc(), Clock::unix_seconds(2026, 12, 31, 23, 59, 58));
    }

    #[test]
    fn rejects_torn_minute_and_year_changes() {
        let mut reads = 0;
        let after = snapshot(
            |index| {
                if index == 0 {
                    reads += 1;
                }
                if reads < 3 {
                    return registers(index);
                }
                match index {
                    0 | 2 | 4 => 0,
                    7 | 8 => 1,
                    9 => 0x27,
                    other => registers(other),
                }
            },
            || true,
        )
        .unwrap();
        assert_eq!(after.utc(), Clock::unix_seconds(2027, 1, 1, 0, 0, 0));
    }

    #[test]
    fn a_stuck_or_frozen_clock_never_produces_a_timestamp() {
        let mut attempts = 0;
        assert!(snapshot(
            |_| 128,
            || {
                attempts += 1;
                attempts < 3
            }
        )
        .is_none());
        assert_eq!(attempts, 3);
        assert!(snapshot(|i| if i == 11 { 130 } else { registers(i) }, || false).is_none());
        for v in [0x6a, 0x60] {
            assert!(snapshot(|i| if i == 0 { v } else { registers(i) }, || false).is_none());
        }
    }

    #[test]
    fn reads_both_hour_modes_and_binary_registers() {
        for (flags, value, hour) in [
            (0, 0x12, 0),
            (0, 0x92, 12),
            (0, 0x89, 21),
            (4, 0x8b, 23),
            (6, 20, 20),
        ] {
            let time = Reading::decode(flags, [1, 1, 1, value, 0, 0]).unwrap();
            assert_eq!(time.hour, hour);
        }
        assert!(Reading::decode(2, [1, 1, 1, 0x83, 0, 0])
            .unwrap()
            .utc()
            .is_none());
    }
}
