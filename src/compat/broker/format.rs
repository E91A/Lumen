use super::{Arguments, Broker, Result, WinError};
use crate::{
    compat::{
        abi::Abi,
        memory::{Space, RUNTIME},
    },
    fixed::Text,
};
use core::fmt::Write;

struct ArgumentsList<'a, 'b> {
    memory: &'a Space<'b>,
    pointer: u64,
    width: usize,
    registers: [u64; 4],
    index: usize,
}
impl ArgumentsList<'_, '_> {
    fn take(&mut self, large: bool) -> Result<u64> {
        if self.index < 4 {
            let value = self.registers[self.index];
            self.index += 1;
            return Ok(value);
        }
        let address = self.pointer;
        let size = if large { 8 } else { self.width };
        self.pointer = address
            .checked_add(size as u64)
            .ok_or(WinError::BadPointer)?;
        let value = if size == 8 {
            self.memory.read_u64(address)
        } else {
            self.memory.read_u32(address).map(u64::from)
        };
        value.ok_or(WinError::BadPointer)
    }
}

enum Number {
    Long,
    Native,
    Int,
}

pub(super) fn render(
    mem: &Space<'_>,
    format: u64,
    arguments: u64,
    width: usize,
) -> Result<Text<4096>> {
    format_text(
        format,
        ArgumentsList {
            memory: mem,
            pointer: arguments,
            width,
            registers: [0; 4],
            index: 4,
        },
    )
}

pub(super) fn direct(
    mem: &Space<'_>,
    format: u64,
    args: Arguments,
    first: usize,
) -> Result<Text<4096>> {
    let width = args.abi.width();
    let (index, skip) = if args.abi == Abi::X64 {
        (first, 40)
    } else {
        (4, (first + 1) * 4)
    };
    let pointer = args
        .sp
        .checked_add(skip as u64)
        .ok_or(WinError::BadPointer)?;
    format_text(
        format,
        ArgumentsList {
            memory: mem,
            pointer,
            width,
            registers: args.registers,
            index,
        },
    )
}

fn format_text(format: u64, mut args: ArgumentsList<'_, '_>) -> Result<Text<4096>> {
    let mem = args.memory;
    let width = args.width;
    let bytes = mem.c_str(format, 8192).ok_or(WinError::BadPointer)?;
    let template = core::str::from_utf8(bytes).map_err(|_| WinError::Parameter)?;
    let mut chars = template.chars().peekable();
    let mut out = Text::new();
    while let Some(c) = chars.next() {
        if c != '%' {
            if !out.push(c) {
                return Err(WinError::Full);
            }
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            if !out.push('%') {
                return Err(WinError::Full);
            }
            continue;
        }
        let left = chars.next_if_eq(&'-').is_some();
        let zero = chars.next_if_eq(&'0').is_some();
        let mut pad = 0;
        while let Some(c) = chars.next_if(char::is_ascii_digit) {
            pad = pad * 10 + (c as usize - '0' as usize);
            if pad > 256 {
                return Err(WinError::Parameter);
            }
        }
        let size = if chars.next_if_eq(&'l').is_some() {
            if chars.next_if_eq(&'l').is_some() {
                Number::Long
            } else {
                Number::Int
            }
        } else if chars.next_if_eq(&'z').is_some() {
            Number::Native
        } else if chars.next_if_eq(&'I').is_some() {
            if chars.next_if_eq(&'6').is_some() {
                if chars.next() != Some('4') {
                    return Err(WinError::Parameter);
                }
                Number::Long
            } else {
                Number::Native
            }
        } else {
            Number::Int
        };
        let spec = chars.next().ok_or(WinError::Parameter)?;
        if !matches!(spec, 'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'p' | 'c' | 's') {
            return Err(WinError::Parameter);
        }
        let raw = args.take(matches!(size, Number::Long))?;
        let large = matches!(size, Number::Long) || matches!(size, Number::Native) && width == 8;
        let unsigned = if large { raw } else { u64::from(raw as u32) };
        let signed = if large {
            raw as i64
        } else {
            i64::from(raw as i32)
        };
        let mut piece = Text::<4096>::new();
        match spec {
            'd' | 'i' => write!(piece, "{signed}"),
            'u' => write!(piece, "{unsigned}"),
            'x' => write!(piece, "{unsigned:x}"),
            'X' => write!(piece, "{unsigned:X}"),
            'o' => write!(piece, "{unsigned:o}"),
            'p' => write!(piece, "{raw:0w$X}", w = width * 2),
            'c' if raw & 0xff < 128 => piece.write_char(raw as u8 as char),
            's' if raw == 0 => piece.write_str("(null)"),
            's' => {
                let s = mem.c_str(raw, 4096).ok_or(WinError::BadPointer)?;
                piece.write_str(core::str::from_utf8(s).map_err(|_| WinError::Parameter)?)
            }
            _ => return Err(WinError::Parameter),
        }
        .map_err(|_| WinError::Full)?;
        let extra = pad.saturating_sub(piece.len());
        let mut part = piece.as_str();
        let fill = if zero && !left && !matches!(spec, 's' | 'c') {
            '0'
        } else {
            ' '
        };
        if fill == '0' && part.starts_with('-') {
            if !out.push('-') {
                return Err(WinError::Full);
            }
            part = &part[1..];
        }
        let padding = |output: &mut Text<4096>| -> Result<()> {
            for _ in 0..extra {
                if !output.push(fill) {
                    return Err(WinError::Full);
                }
            }
            Ok(())
        };
        if !left {
            padding(&mut out)?;
        }
        out.write_str(part).map_err(|_| WinError::Full)?;
        if left {
            padding(&mut out)?;
        }
    }
    Ok(out)
}

impl Broker {
    pub(super) fn vfprintf(&mut self, mem: &Space<'_>, args: Arguments) -> Result<u64> {
        let [_, b, c, d] = args.registers;
        let (stream, fmt, values) = match args.abi {
            Abi::X64 => (b, c, args.fifth(mem)?),
            Abi::X86 => (
                c,
                d,
                u64::from(
                    mem.read_u32(args.sp.checked_add(24).ok_or(WinError::BadPointer)?)
                        .ok_or(WinError::BadPointer)?,
                ),
            ),
        };
        if stream != mem.at(RUNTIME + 128) && stream != mem.at(RUNTIME + 192) {
            return Err(WinError::Handle);
        }
        let text = render(mem, fmt, values, args.abi.width())?;
        self.output.append(text.as_str());
        Ok(text.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, PAGE, SIZE};
    use std::vec;

    #[test]
    fn varargs_are_bounded_and_do_not_write_through_pointers() {
        let mut bytes = vec![0; SIZE];
        let mut mem = Space::new(&mut bytes);
        mem.reset(0x400000);
        mem.map(0, PAGE, Access::Data);
        let base = mem.base();
        mem.write(base, b"%s %06d %X %%\0").unwrap();
        mem.write(base + 32, b"sum\0").unwrap();
        for size in [4usize, 8] {
            let args = base + 64;
            for (i, n) in [base + 32, (-42i64) as u64, 0xface].into_iter().enumerate() {
                mem.write(args + (i * size) as u64, &n.to_le_bytes()[..size])
                    .unwrap();
            }
            assert_eq!(
                render(&mem, base, args, size).unwrap().as_str(),
                "sum -00042 FACE %"
            );
        }
        mem.write(base, b"%n\0").unwrap();
        assert!(render(&mem, base, base + 64, 8).is_err());
        assert_eq!(mem.c_str(base + 32, 4), Some(b"sum".as_slice()));
        mem.write(base, b"%s\0").unwrap();
        assert!(render(&mem, base, u64::MAX, 8).is_err());
    }
}
