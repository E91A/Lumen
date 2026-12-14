use super::{u16_at, Name};

const UNITS: usize = 5 * 13;
#[derive(Default)]
pub(super) struct Names {
    long: Option<Long>,
    invalid: bool,
}
struct Long {
    units: [u16; UNITS],
    count: usize,
    remaining: usize,
    checksum: u8,
}

use crate::storage::files::{finish, valid_char};

impl Names {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn append(&mut self, entry: &[u8]) {
        let index = usize::from(entry[0] & 0x1f);
        if !(1..=5).contains(&index)
            || entry[0] & 0xa0 != 0
            || entry[12] != 0
            || u16_at(entry, 26) != 0
        {
            self.invalid = true;
            return;
        }
        if entry[0] & 0x40 != 0 {
            self.long = Some(Long {
                units: [0xffff; UNITS],
                count: index * 13,
                remaining: index,
                checksum: entry[13],
            });
            self.invalid = false;
        }
        let Some(long) = &mut self.long else {
            self.invalid = true;
            return;
        };
        if long.remaining != index || long.checksum != entry[13] {
            self.invalid = true;
            return;
        }
        long.remaining -= 1;
        for (i, p) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
            .into_iter()
            .enumerate()
        {
            long.units[long.remaining * 13 + i] = u16_at(entry, p);
        }
    }

    pub fn take(&mut self, entry: &[u8]) -> Option<Name> {
        let pending = core::mem::take(self);
        if pending.invalid {
            return None;
        }
        let mut name = Name::new();
        if let Some(long) = pending.long {
            let sum = entry[..11]
                .iter()
                .fold(0u8, |v, b| v.rotate_right(1).wrapping_add(*b));
            if long.remaining != 0 || sum != long.checksum {
                return None;
            }
            let units = &long.units[..long.count];
            let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
            if end < units.len() && units[end + 1..].iter().any(|u| *u != 0xffff) {
                return None;
            }
            for c in char::decode_utf16(units[..end].iter().copied()) {
                let ch = c.ok()?;
                if !valid_char(ch) || ch == '\u{ffff}' || !name.push(ch) {
                    return None;
                }
            }
        } else {
            for (i, field) in [&entry[..8], &entry[8..11]].iter().enumerate() {
                let part = core::str::from_utf8(field).ok()?.trim_end_matches(' ');
                if part.is_empty() {
                    if i == 0 {
                        return None;
                    }
                    continue;
                }
                if i == 1 {
                    name.push('.');
                }
                for c in part.chars() {
                    if !c.is_ascii_graphic() || !valid_char(c) {
                        return None;
                    }
                    name.push(if entry[12] & (8 << i) != 0 {
                        c.to_ascii_lowercase()
                    } else {
                        c
                    });
                }
            }
        }
        finish(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_long_names_only() {
        let mut short = [0; 32];
        short[..11].copy_from_slice(b"PROGRA~1EXE");
        let mut lfn = [0xff; 32];
        lfn[0] = 0x41;
        lfn[11] = 15;
        lfn[12] = 0;
        lfn[26] = 0;
        lfn[27] = 0;
        lfn[13] = short[..11]
            .iter()
            .fold(0u8, |v, b| v.rotate_right(1).wrapping_add(*b));
        for (offset, code) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
            .into_iter()
            .zip("My tools.exe\0".encode_utf16())
        {
            lfn[offset..offset + 2].copy_from_slice(&code.to_le_bytes());
        }
        let mut n = Names::default();
        n.append(&lfn);
        assert_eq!(n.take(&short).unwrap().as_str(), "My tools.exe");
        lfn[13] ^= 1;
        n.append(&lfn);
        assert!(n.take(&short).is_none());
        lfn[13] ^= 1;
        lfn[1] = b'/';
        n.append(&lfn);
        assert!(n.take(&short).is_none());
        assert_eq!(n.take(&short).unwrap().as_str(), "PROGRA~1.EXE");
    }
}
