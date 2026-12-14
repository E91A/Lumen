use super::{numbers, strings::white, Arguments, Result, WinError, MAX_TRANSFER};
use crate::compat::{abi::Abi, memory::Space};

#[derive(Clone, Copy)]
enum Field {
    Number(u32, usize),
    Bytes {
        offset: usize,
        len: usize,
        terminate: bool,
    },
}

impl Field {
    fn len(self) -> usize {
        match self {
            Self::Number(_, width) => width,
            Self::Bytes { len, terminate, .. } => len + usize::from(terminate),
        }
    }
}

fn output_pointer(mem: &Space<'_>, args: Arguments, n: usize) -> Result<u64> {
    let slot = n + 2;
    if args.abi == Abi::X64 && slot < 4 {
        return Ok(args.registers[slot]);
    }
    let offset = (slot + 1) * args.abi.width();
    let at = args
        .sp
        .checked_add(offset as u64)
        .ok_or(WinError::BadPointer)?;
    args.abi.pointer(mem, at).ok_or(WinError::BadPointer)
}

pub(super) fn call(mem: &mut Space<'_>, args: Arguments) -> Result<u64> {
    let [source, template, _, _] = args.registers;
    let input = mem
        .c_str(source, MAX_TRANSFER)
        .ok_or(WinError::BadPointer)?;
    let format = mem.c_str(template, 1024).ok_or(WinError::BadPointer)?;
    let mut fields = [(0, Field::Number(0, 4)); 16];
    let mut count = 0;
    let mut pos = 0;
    let mut converted = false;
    let mut eof = false;
    let mut f = format.iter().copied().peekable();
    while let Some(c) = f.next() {
        if white(c) {
            while input.get(pos).is_some_and(|&ch| white(ch)) {
                pos += 1;
            }
            continue;
        }
        if c != b'%' || f.next_if_eq(&b'%').is_some() {
            if input.get(pos) != Some(&c) {
                eof = pos == input.len();
                break;
            }
            pos += 1;
            continue;
        }
        let skip = f.next_if_eq(&b'*').is_some();
        let mut width = 0;
        while let Some(digit) = f.next_if(u8::is_ascii_digit) {
            width = width * 10 + usize::from(digit - b'0');
            if width > MAX_TRANSFER {
                return Err(WinError::Parameter);
            }
        }
        let size = if f.next_if_eq(&b'h').is_some() {
            if f.next_if_eq(&b'h').is_some() {
                1
            } else {
                2
            }
        } else {
            f.next_if_eq(&b'l');
            4
        };
        let kind = f.next().ok_or(WinError::Parameter)?;
        if kind != b'c' {
            while input.get(pos).is_some_and(|&ch| white(ch)) {
                pos += 1;
            }
        }
        if pos == input.len() {
            eof = true;
            break;
        }
        let remaining = &input[pos..];
        let available = if width == 0 {
            remaining.len()
        } else {
            width.min(remaining.len())
        };
        let field = match kind {
            b'd' | b'u' | b'i' | b'o' | b'x' | b'X' => {
                let base = match kind {
                    b'x' | b'X' => 16,
                    b'o' => 8,
                    b'i' => 0,
                    _ => 10,
                };
                let n = numbers::parse(&remaining[..available], base, matches!(kind, b'i' | b'd'))?;
                if n.end == 0 {
                    break;
                }
                pos += n.end;
                Field::Number(n.bits, size)
            }
            b'c' | b's' if kind == b'c' || width != 0 || skip => {
                let offset = pos;
                let len = if kind == b'c' {
                    if width.max(1) > remaining.len() {
                        eof = true;
                        break;
                    }
                    width.max(1)
                } else {
                    remaining[..available]
                        .iter()
                        .take_while(|&&ch| !white(ch))
                        .count()
                };
                if len == 0 {
                    break;
                }
                pos += len;
                Field::Bytes {
                    offset,
                    len,
                    terminate: kind == b's',
                }
            }
            _ => return Err(WinError::Parameter),
        };
        converted = true;
        if !skip {
            let entry = fields.get_mut(count).ok_or(WinError::Parameter)?;
            let ptr = output_pointer(mem, args, count)?;
            if !mem.writable(ptr, field.len()) {
                return Err(WinError::BadPointer);
            }
            *entry = (ptr, field);
            count += 1;
        }
    }
    for &(ptr, field) in &fields[..count] {
        match field {
            Field::Number(n, size) => mem
                .write(ptr, &n.to_le_bytes()[..size])
                .ok_or(WinError::BadPointer)?,
            Field::Bytes {
                offset,
                len,
                terminate,
            } => {
                mem.copy(ptr, source + offset as u64, len)
                    .ok_or(WinError::BadPointer)?;
                if terminate {
                    mem.write(ptr + len as u64, &[0])
                        .ok_or(WinError::BadPointer)?;
                }
            }
        }
    }
    Ok(if eof && !converted {
        u64::from(u32::MAX)
    } else {
        count as u64
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, PAGE, SIZE};
    use std::vec;

    #[test]
    fn variadic_outputs_cross_register_boundary_and_do_not_trust_invalid_pointers() {
        let mut bytes = vec![0; SIZE];
        let mut mem = Space::new(&mut bytes);
        mem.reset(0x400000);
        mem.map(0, PAGE, Access::Data);
        let p = mem.base();
        for abi in [Abi::X64, Abi::X86] {
            let mut args = Arguments {
                abi,
                sp: p + 512,
                registers: [p, p + 64, 0, 0],
            };
            for (i, pointer) in [p + 128, p + 132, p + 136, p + 140].into_iter().enumerate() {
                if abi == Abi::X64 && i < 2 {
                    args.registers[i + 2] = pointer;
                } else {
                    mem.write(
                        args.sp + ((i + 3) * abi.width()) as u64,
                        &pointer.to_le_bytes()[..abi.width()],
                    )
                    .unwrap();
                }
            }
            mem.write(p, b"0.9.27 beta\0").unwrap();
            mem.write(p + 64, b"%d.%d.%d %4s\0").unwrap();
            assert_eq!(call(&mut mem, args), Ok(4));
            assert_eq!(
                [
                    mem.read_u32(p + 128),
                    mem.read_u32(p + 132),
                    mem.read_u32(p + 136)
                ],
                [Some(0), Some(9), Some(27)]
            );
            assert_eq!(mem.c_str(p + 140, 5), Some(b"beta".as_slice()));
            mem.write(p + 64, b"%d%n\0").unwrap();
            assert_eq!(call(&mut mem, args), Err(WinError::Parameter));
            mem.write(p + 64, b"%d.%d.%d\0").unwrap();
            mem.write(args.sp + (5 * abi.width()) as u64, &[255; 8])
                .unwrap();
            assert_eq!(call(&mut mem, args), Err(WinError::BadPointer));
        }
    }
}
