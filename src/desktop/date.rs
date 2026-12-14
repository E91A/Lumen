use crate::{fixed::Text, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub time: Text<8>,
    pub date: Text<40>,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            time: Text::from_str_lossy("--:--"),
            date: Text::new(),
        }
    }
}

impl Clock {
    pub fn unix_seconds(
        year: u16,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Option<u64> {
        if !(1970..=2099).contains(&year) || second > 59 {
            return None;
        }
        Self::from_local(year, month, day, hour, minute)?;
        let years = u64::from(year - 1970);
        let mut days = years * 365 + (years + 1) / 4;
        let offsets = [0u64, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        days += offsets[usize::from(month - 1)] + u64::from(day - 1);
        if year.is_multiple_of(4) && month > 2 {
            days += 1;
        }
        Some(((days * 24 + u64::from(hour)) * 60 + u64::from(minute)) * 60 + u64::from(second))
    }

    pub fn from_local(year: u16, month: u8, day: u8, hour: u8, minute: u8) -> Option<Self> {
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        let m = month.checked_sub(1)? as usize;
        let name = MONTHS.get(m)?;
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let length = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ][m];
        if day == 0 || day > length || hour > 23 || minute > 59 || year == 0 {
            return None;
        }

        let y = year as usize - usize::from(month < 3);
        let offset = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][m];
        let weekday = (y + y / 4 - y / 100 + y / 400 + offset + day as usize) % 7;
        Some(Self {
            time: text!(8, "{:02}:{:02}", hour, minute),
            date: text!(40, "{}, {} {}", DAYS[weekday], day, name),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_seconds_validate_the_certificate_time() {
        assert_eq!(Clock::unix_seconds(1970, 1, 1, 0, 0, 0), Some(0));
        assert_eq!(Clock::unix_seconds(2000, 1, 1, 0, 0, 0), Some(946_684_800));
        assert_eq!(
            Clock::unix_seconds(2024, 1, 1, 0, 0, 0),
            Some(1_704_067_200)
        );
        assert_eq!(
            Clock::unix_seconds(2024, 3, 1, 0, 0, 0),
            Some(1_709_251_200)
        );
        assert_eq!(Clock::unix_seconds(2023, 2, 29, 1, 0, 0), None);
        assert_eq!(Clock::unix_seconds(2025, 5, 5, 1, 0, 60), None);
    }

    #[test]
    fn calendar_handles_rollover_and_leap_days() {
        let a = Clock::from_local(2026, 12, 14, 9, 4).unwrap();
        assert_eq!(a.time.as_str(), "09:04");
        assert_eq!(a.date.as_str(), "Monday, 14 December");
        assert_eq!(
            Clock::from_local(2000, 2, 29, 23, 59)
                .unwrap()
                .date
                .as_str(),
            "Tuesday, 29 February"
        );
        assert!(Clock::from_local(2100, 2, 29, 11, 0).is_none());
        assert!(Clock::from_local(2027, 0, 1, 0, 0).is_none());
        assert!(Clock::from_local(2027, 1, 1, 24, 0).is_none());
    }
}
