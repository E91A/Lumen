use super::answer::Answer;
use smoltcp::wire::Ipv4Address;

const ENTRIES: usize = 4;
const MAX_TTL: u32 = 30;

struct Entry {
    name: [u8; 253],
    size: u8,
    ip: Ipv4Address,
    until: u64,
}

impl Entry {
    fn matches(&self, host: &str) -> bool {
        &self.name[..usize::from(self.size)] == host.as_bytes()
    }
}

#[derive(Default)]
pub(super) struct Cache {
    items: [Option<Entry>; ENTRIES],
    pub hits: u16,
}

impl Cache {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn find(&mut self, host: &str, ms: u64) -> Option<Ipv4Address> {
        let entry = self
            .items
            .iter()
            .flatten()
            .find(|e| ms < e.until && e.matches(host))?;
        self.hits = self.hits.saturating_add(1);
        Some(entry.ip)
    }

    pub fn store(&mut self, host: &str, answer: &Answer, ms: u64) {
        if host.is_empty() || host.len() > 253 {
            return;
        }
        let existing = self
            .items
            .iter()
            .position(|v| v.as_ref().is_some_and(|e| e.matches(host)));
        if answer.ttl == 0 {
            if let Some(i) = existing {
                self.items[i] = None;
            }
            return;
        }
        let target = existing.unwrap_or_else(|| {
            self.items
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.as_ref().map_or(0, |e| e.until))
                .map_or(0, |(i, _)| i)
        });
        let mut name = [0u8; 253];
        name[..host.len()].copy_from_slice(host.as_bytes());
        self.items[target] = Some(Entry {
            name,
            size: host.len() as u8,
            ip: answer.ip,
            until: ms.saturating_add(u64::from(answer.ttl.min(MAX_TTL)) * 1000),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const IP: Ipv4Address = Ipv4Address::new(93, 184, 216, 34);

    #[test]
    fn only_validated_names_reuse_a_fresh_address() {
        let mut cache = Cache::default();
        cache.store("a.example", &Answer { ip: IP, ttl: 3 }, 200);
        assert!(cache.find("b.example", 250).is_none());
        assert_eq!(cache.find("a.example", 3199), Some(IP));
        assert_eq!(cache.find("a.example", 3200), None);
        assert_eq!(cache.hits, 1);
        cache.store("b.example", &Answer { ip: IP, ttl: 0 }, 3300);
        assert_eq!(cache.find("b.example", 3300), None);
        cache.store("c.example", &Answer { ip: IP, ttl: 65000 }, 3300);
        assert_eq!(cache.find("c.example", 33300), None);
        cache.clear();
        assert_eq!(cache.hits, 0);
        assert!(cache.items.iter().all(Option::is_none));
        assert!(core::mem::size_of::<Cache>() <= 1152);
    }

    #[test]
    fn capacity_and_replacement_are_bounded() {
        let mut cache = Cache::default();
        for (i, key) in ["a.net", "b.org", "c.edu", "d.foo", "e.dev"]
            .iter()
            .enumerate()
        {
            cache.store(
                key,
                &Answer {
                    ip: IP,
                    ttl: i as u32 + 1,
                },
                0,
            );
        }
        assert!(cache.find("a.net", 1).is_none());
        assert_eq!(cache.find("b.org", 1), Some(IP));
        cache.store("b.org", &Answer { ip: IP, ttl: 0 }, 2);
        assert!(cache.find("b.org", 2).is_none());
        assert_eq!(cache.find("e.dev", 2), Some(IP));
    }
}
