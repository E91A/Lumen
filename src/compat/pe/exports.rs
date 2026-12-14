use super::{collection::LIBRARIES, headers::Directory};
use crate::{
    compat::memory::{Access, Space},
    fixed::Text,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct Module {
    pub name: Text<60>,
    pub start: usize,
    pub size: usize,
    pub(super) exports: Directory,
}

#[derive(Default)]
pub(crate) struct Modules {
    pub(super) list: [Module; LIBRARIES],
    pub(super) count: usize,
}

impl Modules {
    pub(crate) fn by_name(&self, dll: &[u8]) -> Option<(usize, Module)> {
        self.list[..self.count]
            .iter()
            .copied()
            .enumerate()
            .find(|(_, m)| m.name.as_str().as_bytes().eq_ignore_ascii_case(dll))
    }

    pub(crate) fn at(&self, space: &Space<'_>, base: u64) -> Option<Module> {
        self.list[..self.count]
            .iter()
            .copied()
            .find(|m| space.at(m.start) == base)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Symbol<'a> {
    Name(&'a [u8]),
    Ordinal(u16),
}

impl Module {
    pub(crate) fn lookup(&self, space: &Space<'_>, symbol: Symbol<'_>) -> Option<u64> {
        let dir = self.exports;
        if dir.len < 40 || dir.offset + dir.len > self.size {
            return None;
        }
        let base = space.at(self.start);
        let offset = |rva: usize, len: usize| {
            if rva == 0 || rva.checked_add(len)? > self.size {
                return None;
            }
            Some(base + rva as u64)
        };
        let number = |rva| space.read_u32(offset(rva, 4)?).map(|v| v as usize);
        let field = |n| number(dir.offset + n);
        let functions = field(20)?;
        let names = field(24)?;
        let table = field(28)?;
        if functions == 0 || functions > 65536 || names > 65536 {
            return None;
        }
        offset(table, functions * 4)?;
        let index = match symbol {
            Symbol::Ordinal(id) => usize::from(id).checked_sub(field(16)?)?,
            Symbol::Name(name) => {
                let strings = field(32)?;
                let ordinals = field(36)?;
                offset(strings, names * 4)?;
                offset(ordinals, names * 2)?;

                let mut low = 0;
                let mut high = names;
                let found = loop {
                    if low == high {
                        return None;
                    }
                    let mid = (low + high) / 2;
                    let rva = number(strings + mid * 4)?;
                    let key = space.c_str(offset(rva, 1)?, 128.min(self.size - rva))?;
                    match name.cmp(key) {
                        core::cmp::Ordering::Less => high = mid,
                        core::cmp::Ordering::Greater => low = mid + 1,
                        core::cmp::Ordering::Equal => break mid,
                    }
                };
                let bytes = space.read(offset(ordinals + found * 2, 2)?, 2)?;
                u16::from_le_bytes(bytes.try_into().ok()?) as usize
            }
        };
        if index >= functions {
            return None;
        }
        let rva = number(table + index * 4)?;

        if (dir.offset..dir.offset + dir.len).contains(&rva)
            || rva >= self.size
            || matches!(space.access(self.start + rva), Access::None)
        {
            return None;
        }
        offset(rva, 1)
    }
}
