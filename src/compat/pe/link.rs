use super::{collection::library_name, exports::Symbol, Error, Headers, Result};
use crate::compat::abi::Abi;
use crate::compat::{
    api::{Api, Imports},
    memory::{Access, Space, CALLBACK_RETURN, GATES},
};
use crate::fixed::Text;
use core::fmt::Write;

pub(crate) fn gate(api: Api) -> usize {
    GATES + 16 * (1 + api as usize)
}

pub(super) fn install_gates(space: &mut Space<'_>, imports: Imports, abi: Abi) -> Result<()> {
    let pass = if abi == Abi::X64 {
        [0x89, 0xc1]
    } else {
        [0x50, 0x50]
    };
    space
        .initialize(
            GATES,
            &[
                pass[0],
                pass[1],
                0xb8,
                Api::ExitProcess as u8,
                0,
                0,
                0,
                0xcd,
                0x80,
                0x0f,
                0x0b,
            ],
        )
        .ok_or(Error::Layout)?;

    space
        .initialize(CALLBACK_RETURN, &[0xcd, 0x80, 0x0f, 0x0b])
        .ok_or(Error::Layout)?;
    for &api in Api::ALL {
        if imports.resolve(api as u64).is_none() {
            continue;
        }

        let ret = if abi == Abi::X64 || api.cdecl() {
            0xc3
        } else {
            0xc2
        };
        let [lo, hi] = (api as u16).to_le_bytes();
        space
            .initialize(
                gate(api),
                &[
                    0xb8,
                    lo,
                    hi,
                    0,
                    0,
                    0xcd,
                    0x80,
                    ret,
                    4 * api.slots() as u8,
                    0,
                ],
            )
            .ok_or(Error::Layout)?;
    }
    Ok(())
}

fn missing(dll: &[u8], symbol: Symbol<'_>) -> Error {
    let mut name = Text::new();
    let mut append = |s: &[u8]| {
        for &ch in s {
            let _ = name.write_char(if ch.is_ascii_graphic() {
                ch as char
            } else {
                '?'
            });
        }
    };
    append(dll);
    append(b"!");
    match symbol {
        Symbol::Name(s) => append(s),
        Symbol::Ordinal(id) => {
            let _ = write!(name, "#{id}");
        }
    }
    Error::Missing(name)
}

fn symbol<'a>(space: &'a Space<'_>, base: u64, h: &Headers<'_>, thunk: u64) -> Result<Symbol<'a>> {
    let ordinal = 1u64 << (h.abi.width() * 8 - 1);
    if thunk & ordinal != 0 {
        if thunk & !(ordinal | 0xffff) != 0 {
            return Err(Error::Import);
        }
        return Ok(Symbol::Ordinal(thunk as u16));
    }
    if thunk >= h.size as u64 {
        return Err(Error::Import);
    }
    let offset = thunk as usize + 2;
    let limit = h.size.checked_sub(offset).ok_or(Error::Import)?.min(128);
    let name = space
        .c_str(base + offset as u64, limit)
        .filter(|s| !s.is_empty())
        .ok_or(Error::Import)?;
    Ok(Symbol::Name(name))
}

pub(super) fn bind(space: &mut Space<'_>, start: usize, h: &Headers<'_>) -> Result<u8> {
    let dir = h.imports;
    let width = h.abi.width();
    let mut requires = 0u8;
    if dir.len == 0 {
        return Ok(0);
    }
    let mut budget = 512;
    let base = space.at(start);
    for i in 0..(dir.len / 20).min(64) {
        let at = space.at(start + dir.offset + i * 20);
        let desc = space.read(at, 20).ok_or(Error::Import)?;
        if desc.iter().all(|&b| b == 0) {
            return Ok(requires);
        }
        let field = |n| {
            space
                .read_u32(at + n)
                .ok_or(Error::Import)
                .map(|v| v as usize)
        };
        let lookup = field(0)?;
        let name = field(12)?;
        let mut target = field(16)?;

        if target == 0 || name == 0 || name >= h.size || !target.is_multiple_of(4) {
            return Err(Error::Import);
        }
        let mut source = if lookup == 0 { target } else { lookup };
        loop {
            if source + width > h.size || target + width > h.size {
                return Err(Error::Import);
            }
            let thunk = h
                .abi
                .pointer(space, space.at(start + source))
                .ok_or(Error::Import)?;
            if thunk == 0 {
                break;
            }
            if budget == 0
                || space.access(start + target) == Access::Code
                || space.access(start + target + width - 1) == Access::Code
            {
                return Err(Error::Import);
            }
            let dll = space
                .c_str(space.at(start + name), 96.min(h.size - name))
                .filter(|name| !name.is_empty())
                .ok_or(Error::Import)?;
            let method = symbol(space, base, h, thunk)?;
            let address = if let Some((index, module)) = space.modules.by_name(dll) {
                requires |= 1 << index;
                module
                    .lookup(space, method)
                    .ok_or_else(|| missing(dll, method))?
            } else if let Some(private) = library_name(dll) {
                return Err(Error::MissingLibrary(Text::from_str_lossy(private)));
            } else if let Symbol::Name(symbol) = method {
                if let Some(offset) = crate::compat::legacy::data(dll, symbol) {
                    space.at(offset)
                } else if let Some(api) = Api::lookup(dll, symbol) {
                    space.imports.allow(api);
                    space.at(gate(api))
                } else {
                    return Err(missing(dll, method));
                }
            } else {
                return Err(missing(dll, method));
            };
            h.abi
                .put_pointer(space, start + target, address)
                .ok_or(Error::Import)?;
            budget -= 1;
            source += width;
            target += width;
        }
    }
    Err(Error::Import)
}
