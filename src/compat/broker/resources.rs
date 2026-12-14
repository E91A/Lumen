use super::{terminated, Api, Arguments, Result, Space, Text, WinError};
use crate::compat::pe::resources::{Key, Table};

enum Identifier {
    Id(u16),
    Name(Text<128>),
}
impl Identifier {
    fn read(mem: &Space<'_>, value: u64, wide: bool) -> Result<Self> {
        if let Ok(id) = u16::try_from(value) {
            return Ok(Self::Id(id));
        }
        let name = terminated::<128>(mem, value, wide)?;
        if let Some(number) = name.as_str().strip_prefix('#') {
            return number
                .parse()
                .map(Self::Id)
                .map_err(|_| WinError::Parameter);
        }
        Ok(Self::Name(name))
    }

    fn key(&self) -> Key<'_> {
        match self {
            Self::Id(i) => Key::Id(*i),
            Self::Name(n) => Key::Name(n.as_str()),
        }
    }
}

fn offset(mem: &Space<'_>, address: u64) -> Result<usize> {
    address
        .checked_sub(mem.base())
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(WinError::Handle)
}

pub(super) fn invoke(mem: &mut Space<'_>, api: Api, args: Arguments) -> Result<u64> {
    use Api::*;
    let [a, b, c, _] = args.registers;
    match api {
        FreeResource => return Ok(0),
        LoadCursorA | LoadCursorW if a == 0 && b == 32512 => return Ok(0x7001),
        LoadIconA | LoadIconW if a == 0 && b == 32512 => return Ok(0x7002),
        LockResource => {
            let pos = offset(mem, a)?;
            let valid = Table::mapped(mem).is_some_and(|table| table.contains(pos));
            return valid.then_some(a).ok_or(WinError::Handle);
        }
        _ if a != 0 && a != mem.base() => return Err(WinError::Handle),
        _ => (),
    }
    let table = Table::mapped(mem).ok_or(WinError::Resource)?;
    match api {
        FindResourceA | FindResourceW => {
            let wide = api == FindResourceW;
            let name = Identifier::read(mem, b, wide)?;
            let kind = Identifier::read(mem, c, wide)?;
            let resource = table
                .get(kind.key(), name.key())
                .ok_or(WinError::Resource)?;
            Ok(mem.at(resource.handle))
        }
        SizeofResource | LoadResource => {
            let resource = table
                .descriptor(offset(mem, b)?)
                .ok_or(WinError::Resource)?;
            Ok(if api == LoadResource {
                mem.at(resource.rva)
            } else {
                resource.bytes.len() as u64
            })
        }
        LoadIconA | LoadIconW => {
            let name = Identifier::read(mem, b, api == LoadIconW)?;
            let group = table
                .get(Key::Id(14), name.key())
                .ok_or(WinError::Resource)?;
            Ok(mem.at(group.handle))
        }
        LoadStringA | LoadStringW => load_string(mem, api, args),
        _ => Err(WinError::Resource),
    }
}

fn load_string(mem: &mut Space<'_>, api: Api, args: Arguments) -> Result<u64> {
    let [_, number, dst, capacity] = args.registers;
    let wide = api == Api::LoadStringW;
    let limit = capacity as i32;
    if limit < 0 || (limit == 0 && !wide) {
        return Err(WinError::Parameter);
    }
    let string = Table::mapped(mem)
        .and_then(|t| t.string(number as u16))
        .ok_or(WinError::Resource)?;
    let count = string.bytes.len() / 2;
    let source = mem.at(string.rva);
    if limit == 0 {
        let pointer = source.to_le_bytes();
        mem.write(dst, &pointer[..args.abi.width()])
            .ok_or(WinError::BadPointer)?;
        return Ok(count as u64);
    }
    let n = count.min(limit as usize - 1);
    if wide {
        if !mem.writable(dst, 2 * (n + 1)) {
            return Err(WinError::BadPointer);
        }
        if n > 0 {
            mem.copy(dst, source, n * 2).ok_or(WinError::BadPointer)?;
        }
        mem.write(dst + (n * 2) as u64, &[0, 0])
            .ok_or(WinError::BadPointer)?;
    } else {
        let mut bytes = [0u8; 1025];
        if n >= bytes.len() {
            return Err(WinError::Parameter);
        }
        for (out, unit) in bytes[..n].iter_mut().zip(string.bytes.chunks_exact(2)) {
            *out = match u16::from_le_bytes([unit[0], unit[1]]) {
                ch @ (0..=127 | 160..=255) => ch as u8,
                _ => b'?',
            };
        }
        mem.write(dst, &bytes[..=n]).ok_or(WinError::BadPointer)?;
    }
    Ok(n as u64)
}
