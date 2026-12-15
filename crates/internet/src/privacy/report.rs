use super::{screen, Kind, Result, Url, BLOCKED};

const RULES: usize = 3;
const LIMIT: usize = 56;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Rule {
    bytes: [u8; LIMIT],
    len: u8,
}

impl Rule {
    pub(super) fn named(name: &str) -> Self {
        let name = if name.len() <= LIMIT {
            name
        } else {
            "Listed tracking domain"
        };
        let mut bytes = [0; LIMIT];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        Self {
            bytes,
            len: name.len() as u8,
        }
    }

    fn label(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("Tracking rule")
    }
}

#[derive(Default)]
pub struct BlockReport {
    total: u16,
    rules: [Option<(Rule, u16)>; RULES],
}

impl BlockReport {
    pub fn total(&self) -> u16 {
        self.total
    }

    pub fn rules(&self) -> impl Iterator<Item = (&str, u16)> {
        self.rules
            .iter()
            .flatten()
            .map(|(rule, n)| (rule.label(), *n))
    }

    pub(crate) fn guard(&mut self, url: &mut Url, kind: Kind) -> Result<()> {
        screen(url, kind).map_err(|rule| {
            self.record(rule);
            BLOCKED
        })
    }

    pub(crate) fn indirect(&mut self, redirect: bool) {
        self.record(Rule::named(if redirect {
            "Tracking redirect"
        } else {
            "Tracking alias"
        }));
    }

    fn record(&mut self, rule: Rule) {
        if self.total == u16::MAX {
            return;
        }
        self.total += 1;
        for slot in &mut self.rules {
            match slot {
                Some((existing, count)) if *existing == rule => {
                    *count += 1;
                    return;
                }
                None => {
                    *slot = Some((rule, 1));
                    return;
                }
                _ => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn only_rules_and_counts_survive_a_denial() {
        let mut report = BlockReport::default();
        for address in [
            "https://private-123.doubleclick.net/visitor/99?id=555",
            "https://private-456.doubleclick.net/other?email=private",
            "https://www.facebook.com/tr?ev=Purchase&user=private",
            "https://site.example/123/pixel.gif?who=alice",
            "https://shop.example/source?fbclid=private",
        ] {
            let mut url = Url::parse(address).unwrap();
            assert_eq!(report.guard(&mut url, Kind::Picture), Err(BLOCKED));
        }
        assert_eq!(report.total(), 5);
        assert_eq!(
            report.rules().collect::<Vec<_>>(),
            [
                ("doubleclick.net", 2),
                ("Facebook pixel", 1),
                ("pixel.gif", 1)
            ]
        );
        assert!(core::mem::size_of::<BlockReport>() <= 192);
    }

    #[test]
    fn saturation_and_dns_deny_never_capture_a_target_name() {
        let mut report = BlockReport::default();
        report.indirect(false);
        for _ in 0..=u16::MAX {
            report.indirect(true);
        }
        assert_eq!(report.total(), u16::MAX);
        assert_eq!(
            report.rules().collect::<Vec<_>>(),
            [("Tracking alias", 1), ("Tracking redirect", u16::MAX - 1)]
        );
    }
}
