use core::cmp::Ordering;

const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/trackers.idx"));
const DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/trackers.dat"));

const CODES: &[u8; 512] = include_bytes!(concat!(env!("OUT_DIR"), "/trackers.codes"));

fn offset(i: usize) -> usize {
    let start = i * 4;
    u32::from_le_bytes(INDEX[start..start + 4].try_into().unwrap()) as usize
}

fn head(start: usize) -> &'static [u8] {
    &DATA[start + 1..start + 1 + usize::from(DATA[start])]
}

fn length(n: u8, at: &mut usize) -> usize {
    if n < 15 {
        return usize::from(n);
    }
    let value = DATA[*at];
    *at += 1;
    usize::from(value)
}

fn expand(at: usize, output: &mut [u8]) -> usize {
    let mut pos = at * 8;
    for ch in output {
        let i = pos >> 3;
        let pair = u16::from_le_bytes([DATA[i], DATA[i + 1]]);
        let token = usize::from((pair >> (pos & 7)) as u8) * 2;
        *ch = CODES[token];
        pos += usize::from(CODES[token + 1]);
    }
    pos.div_ceil(8)
}

fn contains(target: &[u8]) -> bool {
    let (mut low, mut high) = (0, INDEX.len() / 4 - 1);
    while low < high {
        let middle = low + (high - low) / 2;
        match head(offset(middle)).cmp(target) {
            Ordering::Equal => return true,
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
        }
    }
    if low == 0 {
        return false;
    }
    let start = offset(low - 1);
    let end = offset(low);
    let first = head(start);
    let mut at = start + 1 + first.len();
    let mut current = [0u8; 253];
    current[..first.len()].copy_from_slice(first);
    while at < end {
        let lengths = DATA[at];
        at += 1;
        let prefix = length(lengths >> 4, &mut at);
        let size = prefix + 1 + length(lengths & 15, &mut at);
        at = expand(at, &mut current[prefix..size]);
        match current[..size].cmp(target) {
            Ordering::Less => (),
            Ordering::Equal => return true,
            Ordering::Greater => return false,
        }
    }
    false
}

pub(super) fn blocked(host: &str) -> bool {
    rule(host).is_some()
}

pub(super) fn rule(host: &str) -> Option<&str> {
    if host.len() > 253 || !host.is_ascii() {
        return Some("Invalid domain");
    }
    let mut reversed = [0u8; 253];
    for (slot, source) in reversed.iter_mut().zip(host.bytes().rev()) {
        *slot = source.to_ascii_lowercase();
    }
    let mut size = host.len();
    while size > 0 {
        if contains(&reversed[..size]) {
            return Some(&host[host.len() - size..]);
        }
        let Some(boundary) = reversed[..size].iter().rposition(|&b| b == b'.') else {
            break;
        };
        size = boundary;
    }
    None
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
        let bytes = DATA.len() + INDEX.len() + CODES.len();
        assert!(bytes < 800 * 1024, "Tracker index needs {bytes} bytes");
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
