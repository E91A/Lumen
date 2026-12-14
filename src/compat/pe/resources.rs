use super::Headers;
use crate::compat::memory::{Access, Space};

const SUBDIRECTORY: usize = 1 << 31;
const LIMIT: usize = 2048;

pub(super) fn word(b: &[u8], pos: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(pos..pos + 2)?.try_into().ok()?) as usize)
}

pub(super) fn dword(b: &[u8], pos: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(pos..pos + 4)?.try_into().ok()?) as usize)
}

#[derive(Clone, Copy)]
pub(crate) enum Key<'a> {
    First,
    Id(u16),
    Name(&'a str),
}

pub(crate) struct Resource<'a> {
    pub handle: usize,
    pub rva: usize,
    pub bytes: &'a [u8],
}

pub(crate) struct Table<'a> {
    start: usize,
    data: &'a [u8],
}
impl<'a> Table<'a> {
    pub(super) fn file(file: &'a [u8]) -> Option<Self> {
        let h = Headers::decode(file).ok()?;
        let r = h.resources;
        if r.len == 0 {
            return None;
        }
        for s in h.sections() {
            let s = s.ok()?;
            if s.access != Access::Read || r.offset < s.rva {
                continue;
            }
            let delta = r.offset - s.rva;
            if let Some(data) = s.data.get(delta..delta + r.len) {
                return Some(Self {
                    start: r.offset,
                    data,
                });
            }
        }
        None
    }

    pub(crate) fn mapped(space: &'a Space<'_>) -> Option<Self> {
        let (start, len) = space.resources?;
        Some(Self {
            start,
            data: space.read(space.at(start), len)?,
        })
    }

    fn matches(&self, id: usize, key: Key<'_>) -> Option<bool> {
        match key {
            Key::First => Some(true),
            Key::Id(n) => Some(id == n as usize),
            Key::Name(_) if id & SUBDIRECTORY == 0 => Some(false),
            Key::Name(name) => {
                let pos = id & !SUBDIRECTORY;
                let units = word(self.data, pos)?;
                if units > 128 {
                    return Some(false);
                }
                let bytes = self.data.get(pos + 2..pos + 2 + 2 * units)?;
                let text = bytes
                    .chunks_exact(2)
                    .map(|p| u16::from_le_bytes([p[0], p[1]]));
                let lower = |unit: u16| {
                    if unit < 128 {
                        (unit as u8).to_ascii_lowercase() as u16
                    } else {
                        unit
                    }
                };
                Some(text.map(lower).eq(name.encode_utf16().map(lower)))
            }
        }
    }

    fn child(&self, parent: usize, key: Key<'_>, branch: bool) -> Option<usize> {
        let count = word(self.data, parent + 12)? + word(self.data, parent + 14)?;
        if count > LIMIT {
            return None;
        }
        let entries = self.data.get(parent + 16..parent + 16 + count * 8)?;
        for entry in entries.chunks_exact(8) {
            if self.matches(dword(entry, 0)?, key)? {
                let link = dword(entry, 4)?;
                if (link & SUBDIRECTORY != 0) != branch || link & 3 != 0 {
                    return None;
                }
                return Some(link & !SUBDIRECTORY);
            }
        }
        None
    }

    pub(crate) fn get(&self, kind: Key<'_>, key: Key<'_>) -> Option<Resource<'a>> {
        let types = self.child(0, kind, true)?;
        let names = self.child(types, key, true)?;
        let language = self.child(names, Key::First, false)?;
        self.descriptor(self.start + language)
    }

    pub(crate) fn descriptor(&self, handle: usize) -> Option<Resource<'a>> {
        let pos = handle.checked_sub(self.start)?;
        let desc = self.data.get(pos..pos.checked_add(16)?)?;
        if pos & 3 != 0 || dword(desc, 12)? != 0 {
            return None;
        }
        let rva = dword(desc, 0)?;
        let start = rva.checked_sub(self.start)?;
        let len = dword(desc, 4)?;
        let bytes = self.data.get(start..start + len)?;
        Some(Resource { handle, rva, bytes })
    }

    pub(crate) fn contains(&self, offset: usize) -> bool {
        (self.start..self.start + self.data.len()).contains(&offset)
    }

    pub(crate) fn string(&self, id: u16) -> Option<Resource<'a>> {
        let item = self.get(Key::Id(6), Key::Id(1 + id / 16))?;
        let mut p = 0;
        for i in 0..=id % 16 {
            let len = word(item.bytes, p)? * 2;
            p += 2;
            let bytes = item.bytes.get(p..p + len)?;
            if i == id % 16 {
                return Some(Resource {
                    rva: item.rva + p,
                    bytes,
                    ..item
                });
            }
            p += len;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob() -> [u8; 144] {
        let mut data = [0; 144];
        for (i, key) in [6u8, 13, 9].into_iter().enumerate() {
            let at = i * 24;
            data[at + 14] = 1;
            data[at + 16] = key;
            data[at + 20] = at as u8 + 24;
            if i < 2 {
                data[at + 23] = 0x80;
            }
        }
        data[72..76].copy_from_slice(&0x1060u32.to_le_bytes());
        data[76] = 48;
        data[114..120].copy_from_slice(&[2, 0, b'H', 0, b'i', 0]);
        data
    }

    #[test]
    fn verifies_an_exact_three_level_path_and_counted_strings() {
        let bytes = blob();
        let table = Table {
            start: 4096,
            data: &bytes,
        };
        let s = table.string(201).unwrap();
        assert_eq!(s.bytes, b"H\0i\0");
        assert_eq!(s.rva, 4096 + 116);
        assert!(table.string(32).is_none());
        assert!(table.descriptor(usize::MAX).is_none());
        for len in 0..bytes.len() {
            let truncated = Table {
                start: 4096,
                data: &bytes[..len],
            };
            assert!(truncated.string(201).is_none());
        }
    }

    #[test]
    fn bad_or_cyclic_directory_links_cannot_escape_the_resource_span() {
        for pos in [14, 21, 23, 44, 47, 68, 71, 73, 79, 84, 114] {
            let mut bytes = blob();
            bytes[pos] ^= 0xff;
            let table = Table {
                start: 4096,
                data: &bytes,
            };
            assert!(table.string(201).is_none(), "byte {pos}");
        }
    }
}
