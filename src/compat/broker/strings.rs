use super::{Result, WinError};
use crate::{compat::memory::Space, fixed::Text};

pub(super) fn terminated<const N: usize>(mem: &Space<'_>, va: u64, wide: bool) -> Result<Text<N>> {
    if !wide {
        let bytes = mem.c_str(va, N + 1).ok_or(WinError::BadPointer)?;
        let text = core::str::from_utf8(bytes).map_err(|_| WinError::Parameter)?;
        return Ok(Text::from_str_lossy(text));
    }
    let mut buffer = [0u16; N];
    for i in 0..=N {
        let addr = va.checked_add(2 * i as u64).ok_or(WinError::BadPointer)?;
        let pair = mem.read(addr, 2).ok_or(WinError::BadPointer)?;
        let ch = u16::from_le_bytes([pair[0], pair[1]]);
        if ch == 0 {
            let mut out = Text::new();
            for c in char::decode_utf16(buffer[..i].iter().copied()) {
                if !out.push(c.unwrap_or(char::REPLACEMENT_CHARACTER)) {
                    return Err(WinError::Parameter);
                }
            }
            return Ok(out);
        }
        if i == N {
            break;
        }
        buffer[i] = ch;
    }
    Err(WinError::Parameter)
}

use super::Arguments;
use crate::compat::api::Api;

const LIMIT: usize = super::MAX_TRANSFER * 64;

fn prefix<'a>(mem: &'a Space<'_>, addr: u64, cap: usize) -> Result<&'a [u8]> {
    mem.c_str(addr, cap)
        .or_else(|| mem.read(addr, cap))
        .ok_or(WinError::BadPointer)
}

pub(super) fn c_call(mem: &mut Space<'_>, api: Api, args: Arguments) -> Result<u64> {
    use Api::*;
    let [a, b, c, _] = args.registers;
    let value = match api {
        Islower | Isupper | Isspace => {
            let ch = a as u8;
            u64::from(
                a as u32 <= 255
                    && match api {
                        Islower => ch.is_ascii_lowercase(),
                        Isupper => ch.is_ascii_uppercase(),
                        _ => white(ch),
                    },
            )
        }
        Strlwr => {
            let len = mem.c_str(a, LIMIT).ok_or(WinError::BadPointer)?.len();
            mem.lowercase(a, len).ok_or(WinError::BadPointer)?;
            a
        }
        Strchr | Strrchr => {
            let needle = b as u8;
            let source = mem.c_str(a, LIMIT).ok_or(WinError::BadPointer)?;
            let pos = if needle == 0 {
                Some(source.len())
            } else if api == Strchr {
                source.iter().position(|&x| x == needle)
            } else {
                source.iter().rposition(|&x| x == needle)
            };
            pos.map_or(0, |n| a + n as u64)
        }
        Stricmp | Strnicmp => {
            if api == Strnicmp && c == 0 {
                return Ok(0);
            }
            let read = |addr| {
                if api == Strnicmp {
                    if c > LIMIT as u64 {
                        return Err(WinError::Parameter);
                    }
                    prefix(mem, addr, c as usize)
                } else {
                    mem.c_str(addr, LIMIT).ok_or(WinError::BadPointer)
                }
            };
            let left = read(a)?.iter().map(u8::to_ascii_lowercase);
            let right = read(b)?.iter().map(u8::to_ascii_lowercase);
            match left.cmp(right) {
                core::cmp::Ordering::Less => u64::from(u32::MAX),
                core::cmp::Ordering::Equal => 0,
                core::cmp::Ordering::Greater => 1,
            }
        }
        Strcat | Strncat => {
            let offset = mem.c_str(a, LIMIT).ok_or(WinError::BadPointer)?.len();
            if api == Strncat && c == 0 {
                return Ok(a);
            }
            let n = if api == Strcat {
                mem.c_str(b, LIMIT).ok_or(WinError::BadPointer)?.len()
            } else {
                if c > LIMIT as u64 {
                    return Err(WinError::Parameter);
                }
                prefix(mem, b, c as usize)?.len()
            };
            let at = a + offset as u64;
            if offset + n >= LIMIT || !mem.writable(at, n + 1) {
                return Err(WinError::BadPointer);
            }
            mem.copy(at, b, n).ok_or(WinError::BadPointer)?;
            mem.write(at + n as u64, &[0]).ok_or(WinError::BadPointer)?;
            a
        }
        Strcpy => {
            let len = mem.c_str(b, LIMIT).ok_or(WinError::BadPointer)?.len() + 1;
            mem.copy(a, b, len).ok_or(WinError::BadPointer)?;
            a
        }
        Strncpy => {
            if c == 0 {
                return Ok(a);
            }
            if c > LIMIT as u64 || !mem.writable(a, c as usize) {
                return Err(WinError::BadPointer);
            }
            let len = prefix(mem, b, c as usize)?.len();
            mem.copy(a, b, len).ok_or(WinError::BadPointer)?;
            if len < c as usize {
                mem.zero(a + len as u64, c as usize - len)
                    .ok_or(WinError::BadPointer)?;
            }
            a
        }
        _ => return Err(WinError::Parameter),
    };
    Ok(value)
}

pub(super) fn white(ch: u8) -> bool {
    matches!(ch, b' ' | 9..=13)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, PAGE, SIZE};
    use std::vec;

    #[test]
    fn bounded_copy_is_padded_and_search_includes_terminator() {
        let mut bytes = vec![0; SIZE];
        let mut mem = Space::new(&mut bytes);
        mem.reset(0x400000);
        mem.map(0, PAGE, Access::Data);
        let p = mem.base();
        mem.write(p, b"Lumen\0lUMEn\0").unwrap();
        mem.write(p + 20, b"XXXXXXXXX").unwrap();
        let mut call = |api, a, b, c| {
            c_call(
                &mut mem,
                api,
                Arguments {
                    registers: [a, b, c, 0],
                    ..Default::default()
                },
            )
        };
        assert_eq!(call(Api::Stricmp, p, p + 6, 0), Ok(0));
        assert_eq!(call(Api::Strchr, p, 0, 0), Ok(p + 5));
        assert_eq!(call(Api::Strrchr, p, u64::from(b'n'), 0), Ok(p + 4));
        assert_eq!(call(Api::Strncpy, p + 20, p, 8), Ok(p + 20));
        assert_eq!(
            call(Api::Strncpy, p + 20, p, u64::MAX),
            Err(WinError::BadPointer)
        );
        assert_eq!(mem.read(p + 20, 9), Some(b"Lumen\0\0\0X".as_slice()));
    }
}
