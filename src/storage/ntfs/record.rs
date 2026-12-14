use super::{runs::Runs, u16_at, u32_at, u64_at, Error, Result, Volume, SECTOR};

pub(super) const DATA: u32 = 0x80;
pub(super) const INDEX_NAME: &[u8] = b"$\x00I\x003\x000\x00";
pub(super) const FILE_NAME: u32 = 0x30;
pub(super) const UNAVAILABLE: u32 =
    0x0000_0006 | 0x0000_0200 | 0x0000_0400 | 0x0000_0800 | 0x0000_4000;

pub(super) fn restore(bytes: &mut [u8], magic: &[u8; 4], minimum: usize) -> Result<usize> {
    if bytes.len() < SECTOR || !bytes.len().is_multiple_of(SECTOR) || &bytes[..4] != magic {
        return Err(Error::Layout);
    }
    let pos = u16_at(bytes, 4) as usize;
    let count = u16_at(bytes, 6) as usize;
    let end = pos + 2 * count;
    if pos < minimum
        || !pos.is_multiple_of(2)
        || end > SECTOR - 2
        || count != 1 + bytes.len() / SECTOR
    {
        return Err(Error::Layout);
    }
    let marker = u16_at(bytes, pos);
    for i in 1..count {
        let at = i * SECTOR - 2;
        if u16_at(bytes, at) != marker {
            return Err(Error::Verification);
        }
        bytes.copy_within(pos + 2 * i..pos + 2 * i + 2, at);
    }
    Ok(end)
}

pub(super) struct Record<'a> {
    header: &'a [u8],
    attrs: &'a [u8],
}
pub(super) struct Attribute<'a> {
    pub kind: u32,
    raw: &'a [u8],
    name: &'a [u8],
    minimum: usize,
}

impl<'a> Attribute<'a> {
    pub fn resident(&self) -> Result<&'a [u8]> {
        if self.raw[8] != 0 || u16_at(self.raw, 12) != 0 {
            return Err(Error::Unsupported);
        }
        let len = u32_at(self.raw, 16) as usize;
        let pos = u16_at(self.raw, 20) as usize;
        if pos < self.minimum {
            return Err(Error::Layout);
        }
        self.raw.get(pos..pos + len).ok_or(Error::Layout)
    }

    pub fn inline(&self) -> bool {
        self.raw[8] == 0
    }

    pub fn runs(&self, volume: &Volume) -> Result<Runs> {
        if self.inline() {
            return Err(Error::Layout);
        }
        let start = u16_at(self.raw, 32) as usize;
        if start < self.minimum {
            return Err(Error::Layout);
        }
        Runs::parse(volume, self.raw, start)
    }

    pub fn length(&self, volume: &Volume) -> Result<u64> {
        if self.inline() {
            return Ok(self.resident()?.len() as u64);
        }
        self.runs(volume).map(|stream| stream.length)
    }
}

impl<'a> Record<'a> {
    pub fn parse(bytes: &'a mut [u8], number: u32, sequence: Option<u16>) -> Result<Self> {
        let restored = restore(bytes, b"FILE", 42)?;
        let offset = u16_at(bytes, 20) as usize;
        let used = u32_at(bytes, 24) as usize;
        if offset < restored
            || !offset.is_multiple_of(8)
            || used < offset + 4
            || used > bytes.len()
            || u32_at(bytes, 28) as usize != bytes.len()
            || u16_at(bytes, 22) & 1 == 0
            || u16_at(bytes, 18) == 0
            || u64_at(bytes, 32) != 0
            || sequence.is_some_and(|s| s != u16_at(bytes, 16))
        {
            return Err(Error::Verification);
        }

        if u16_at(bytes, 4) >= 48 && u32_at(bytes, 44) != number {
            return Err(Error::Verification);
        }
        let record = Self {
            header: &bytes[..offset],
            attrs: &bytes[offset..used],
        };
        record.each(|_| Ok(()))?;
        Ok(record)
    }

    pub fn sequence(&self) -> u16 {
        u16_at(self.header, 16)
    }

    pub fn directory(&self) -> bool {
        u16_at(self.header, 22) & 2 != 0
    }

    fn each(&self, mut visit: impl FnMut(Attribute<'a>) -> Result<()>) -> Result<()> {
        let mut rest = self.attrs;
        while rest.len() >= 4 {
            let kind = u32_at(rest, 0);
            if kind == u32::MAX {
                return Ok(());
            }
            if rest.len() < 16 {
                return Err(Error::Layout);
            }
            let length = u32_at(rest, 4) as usize;
            let min = match rest[8] {
                0 => 24,
                1 => 64,
                _ => return Err(Error::Layout),
            };
            if length < min || !length.is_multiple_of(8) || length > rest.len() {
                return Err(Error::Layout);
            }
            let (raw, next) = rest.split_at(length);
            let name_len = 2 * raw[9] as usize;
            let pos = if name_len == 0 {
                min
            } else {
                u16_at(raw, 10) as usize
            };
            if pos < min || !pos.is_multiple_of(2) || pos + name_len > length {
                return Err(Error::Layout);
            }
            visit(Attribute {
                kind,
                raw,
                name: &raw[pos..pos + name_len],
                minimum: pos + name_len,
            })?;
            rest = next;
        }
        Err(Error::Layout)
    }

    pub fn attribute(&self, kind: u32, name: &[u8]) -> Result<Option<Attribute<'a>>> {
        let mut found = None;
        self.each(|attr| {
            if attr.kind == kind && attr.name == name {
                if found.is_some() {
                    return Err(Error::Unsupported);
                }
                found = Some(attr);
            }
            Ok(())
        })?;
        Ok(found)
    }

    pub fn require(&self, kind: u32, name: &[u8]) -> Result<Attribute<'a>> {
        self.attribute(kind, name)?.ok_or(Error::Layout)
    }

    pub fn verify_name(&self, parent: u64, expected: &str) -> Result<()> {
        let info = self.require(0x10, b"")?.resident()?;
        if info.len() < 36
            || u32_at(info, 32) & UNAVAILABLE != 0
            || self.attribute(0x20, b"")?.is_some()
        {
            return Err(Error::Unsupported);
        }
        let mut ok = false;
        self.each(|attr| {
            if attr.kind == FILE_NAME {
                let data = attr.resident()?;
                if data.len() < 66 || data.len() < 66 + 2 * data[64] as usize {
                    return Err(Error::Layout);
                }
                let name = &data[66..66 + 2 * data[64] as usize];
                ok |= u64_at(data, 0) == parent
                    && data[65] != 2
                    && name
                        .chunks_exact(2)
                        .map(|w| u16_at(w, 0))
                        .eq(expected.encode_utf16());
            }
            Ok(())
        })?;
        if !ok {
            return Err(Error::Verification);
        }
        Ok(())
    }
}
