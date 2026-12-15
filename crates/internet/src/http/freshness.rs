#[derive(Default)]
pub(super) struct Freshness {
    lifetime: Option<u32>,
    sent: Option<u64>,
    age: Option<u32>,
    disabled: bool,
}

impl Freshness {
    pub fn field(&mut self, name: &str, value: &str) {
        if self.disabled {
            return;
        }
        self.disabled = match name {
            "cache-control" => !value.split(',').all(|field| {
                let directive = field.trim_ascii();
                if let Some((key, seconds)) = directive.split_once('=') {
                    if !key.eq_ignore_ascii_case("max-age") || self.lifetime.is_some() {
                        return false;
                    }
                    self.lifetime = decimal(seconds);
                    self.lifetime.is_some()
                } else {
                    ["public", "immutable", "must-revalidate"]
                        .iter()
                        .any(|key| key.eq_ignore_ascii_case(directive))
                }
            }),
            "age" => {
                self.age.is_some() || {
                    self.age = decimal(value);
                    self.age.is_none()
                }
            }
            "date" => {
                self.sent.is_some() || {
                    self.sent = http_date(value);
                    self.sent.is_none()
                }
            }
            "vary" => !value
                .split(',')
                .all(|key| matches_static_field(key.trim_ascii())),
            "pragma" | "set-cookie" | "content-range" | "trailer" | "clear-site-data" => true,
            _ => false,
        };
    }

    pub fn remaining(&self, utc: u64, elapsed_ms: u64) -> Option<(u32, u32)> {
        if self.disabled {
            return None;
        }
        let sent = self.sent?;
        let delay = elapsed_ms.div_ceil(1000);
        let now = utc.checked_add(delay)?;
        if sent > now.checked_add(5)? {
            return None;
        }
        let age = now
            .saturating_sub(sent)
            .max(u64::from(self.age.unwrap_or(0)).checked_add(delay)?);
        let age = u32::try_from(age).ok()?;
        let seconds = self.lifetime?.checked_sub(age)?.min(30);
        (seconds > 0).then_some((seconds, age))
    }
}

fn matches_static_field(key: &str) -> bool {
    ["accept", "accept-encoding", "user-agent", "host"]
        .iter()
        .any(|item| key.eq_ignore_ascii_case(item))
}

fn decimal(value: &str) -> Option<u32> {
    if value.is_empty() || !value.as_bytes().iter().all(u8::is_ascii_digit) {
        return None;
    }
    value.parse().ok()
}

fn http_date(value: &str) -> Option<u64> {
    if !value.is_ascii()
        || value.len() != 29
        || &value[3..5] != ", "
        || &value[7..8] != " "
        || &value[11..12] != " "
        || &value[16..17] != " "
        || &value[19..20] != ":"
        || &value[22..23] != ":"
        || &value[25..] != " GMT"
    {
        return None;
    }
    let year = decimal(&value[12..16])?;
    if !(1970..=9999).contains(&year) {
        return None;
    }
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|&s| s == &value[8..11])?;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let months = [
        31,
        28 + u32::from(leap),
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
    ];
    let day = decimal(&value[5..7])?;
    if !(1..=months[month]).contains(&day) {
        return None;
    }
    let leaps = |y: u32| y / 4 - y / 100 + y / 400;
    let days = (year - 1970) * 365 + leaps(year - 1) - leaps(1969)
        + months[..month].iter().sum::<u32>()
        + day
        - 1;
    let weekday = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days as usize % 7];
    let (h, m, s) = (
        decimal(&value[17..19])?,
        decimal(&value[20..22])?,
        decimal(&value[23..25])?,
    );
    if weekday != &value[..3] || h >= 24 || m >= 60 || s >= 60 {
        return None;
    }
    Some(u64::from(days) * 86400 + u64::from(h * 3600 + m * 60 + s))
}

#[cfg(test)]
mod tests {
    use super::*;
    const DATE: &str = "Sun, 06 Nov 1994 08:49:37 GMT";
    const TIME: u64 = 784111777;

    #[test]
    fn dates_require_unambiguous_valid_calendar_and_time() {
        assert_eq!(http_date(DATE), Some(TIME));
        assert_eq!(http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(http_date("Thu, 29 Feb 2024 00:00:00 GMT"), Some(1709164800));
        for value in [
            "Wed, 29 Feb 2023 00:00:00 GMT",
            "Thu, 01 Jan 1970 24:00:00 GMT",
            "Wed, 01 Jan 1970 00:00:00 GMT",
            "Sat, 31 Apr 2021 12:00:00 GMT",
            "invalid",
        ] {
            assert_eq!(http_date(value), None);
        }
    }

    #[test]
    fn reuse_is_explicit_short_lived_and_adjusted_for_age_and_transfer() {
        let mut policy = Freshness::default();
        policy.field("date", DATE);
        assert!(policy.remaining(TIME, 10).is_none());
        policy.field("cache-control", "public, MAX-AGE=600, immutable");
        policy.field("vary", "Accept-Encoding, User-Agent");
        assert_eq!(policy.remaining(TIME, 20), Some((30, 1)));
        assert_eq!(policy.remaining(TIME + 595, 1201), Some((3, 597)));
        policy.field("age", "596");
        assert_eq!(policy.remaining(TIME, 100), Some((3, 597)));
        assert_eq!(policy.remaining(TIME, 3001), None);
        assert_eq!(policy.remaining(TIME - 60, 1), None);
        assert_eq!(policy.remaining(TIME + 602, 1), None);
    }

    #[test]
    fn ambiguity_or_restrictions_disable_reuse() {
        for (name, value) in [
            ("cache-control", "no-cache"),
            ("cache-control", "no-store"),
            ("cache-control", "private"),
            ("cache-control", "max-age=123"),
            ("cache-control", "extension"),
            ("pragma", "no-cache"),
            ("vary", "*"),
            ("vary", "Cookie"),
            ("set-cookie", "a=b"),
            ("content-range", "bytes 0-5/6"),
            ("date", DATE),
            ("age", "99999999999"),
            ("age", "-1"),
        ] {
            let mut policy = Freshness::default();
            policy.field("date", DATE);
            policy.field("cache-control", "max-age=300");
            policy.field(name, value);
            assert!(policy.remaining(TIME, 100).is_none(), "{name}");
        }
    }
}
