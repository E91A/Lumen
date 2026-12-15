use core::cmp::Ordering;

const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/trackers.idx"));
const DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/trackers.dat"));

fn offset(i: usize) -> usize {
    let start = i * 4;
    u32::from_le_bytes(INDEX[start..start + 4].try_into().unwrap()) as usize
}

fn contains(target: &[u8]) -> bool {
    let (mut low, mut high) = (0, INDEX.len() / 4 - 1);
    while low < high {
        let middle = low + (high - low) / 2;
        let cursor = offset(middle);
        let end = cursor + 2 + usize::from(DATA[cursor + 1]);
        if &DATA[cursor + 2..end] <= target {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    if low == 0 {
        return false;
    }
    let mut entries = &DATA[offset(low - 1)..offset(low)];
    let mut current = [0u8; 253];
    while !entries.is_empty() {
        let start = usize::from(entries[0]);
        let length = usize::from(entries[1]);
        let end = start + length;
        current[start..end].copy_from_slice(&entries[2..2 + length]);
        match current[..end].cmp(target) {
            Ordering::Less => entries = &entries[2 + length..],
            Ordering::Equal => return true,
            Ordering::Greater => return false,
        }
    }
    false
}

pub(super) fn blocked(host: &str) -> bool {
    if host.len() > 253 {
        return true;
    }
    let mut reversed = [0u8; 253];
    for (slot, source) in reversed.iter_mut().zip(host.bytes().rev()) {
        *slot = source.to_ascii_lowercase();
    }
    let mut size = host.len();
    while size > 0 {
        if contains(&reversed[..size]) {
            return true;
        }
        let Some(boundary) = reversed[..size].iter().rposition(|&b| b == b'.') else {
            break;
        };
        size = boundary;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_rule_survives_compression() {
        for list in [
            include_str!("../../../../assets/privacy/1hosts-lite.txt"),
            include_str!("../../../../assets/privacy/services.txt"),
        ] {
            for entry in list.lines() {
                let bytes: alloc::vec::Vec<_> = entry.bytes().rev().collect();
                assert!(contains(&bytes), "{entry}");
            }
        }
        assert!(DATA.len() + INDEX.len() < 1300 * 1024);
    }

    #[test]
    fn matching_observes_dns_label_boundaries() {
        for item in [
            "google-analytics.com",
            "Region1.GOOGLE-Analytics.com",
            "a.b.c.doubleclick.net",
            "googletagmanager.com",
            "www.hotjar.com",
        ] {
            assert!(blocked(item), "{item}");
        }
        for item in [
            "org",
            "example.org",
            "abcgoogle-analytics.com",
            "doubleclick.net.example.org",
            "notdoubleclick.net",
            "www.facebook.com",
            "static.xx.fbcdn.net",
            "lite.duckduckgo.com",
            "www.google.com",
        ] {
            assert!(!blocked(item), "{item}");
        }
    }
}
