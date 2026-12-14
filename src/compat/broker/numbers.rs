use super::{strings::white, Arguments, Result, WinError, MAX_TRANSFER};
use crate::compat::{api::Api, legacy, memory::Space};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Number {
    pub bits: u32,
    pub end: usize,
    overflow: bool,
}

fn digit(ch: u8) -> u32 {
    match ch {
        b'0'..=b'9' => u32::from(ch - b'0'),
        b'a'..=b'z' | b'A'..=b'Z' => u32::from(ch.to_ascii_lowercase() - b'a') + 10,
        _ => u32::MAX,
    }
}

pub(super) fn parse(s: &[u8], mut base: u32, signed: bool) -> Result<Number> {
    if base != 0 && !(2..=36).contains(&base) {
        return Err(WinError::Parameter);
    }
    let mut i = s.iter().take_while(|&&ch| white(ch)).count();
    let negative = s.get(i) == Some(&b'-');
    if negative || s.get(i) == Some(&b'+') {
        i += 1;
    }
    if base == 0 || base == 16 {
        if s.get(i) == Some(&b'0')
            && matches!(s.get(i + 1), Some(b'x' | b'X'))
            && s.get(i + 2).is_some_and(|&ch| digit(ch) < 16)
        {
            i += 2;
            base = 16;
        } else if base == 0 {
            base = if s.get(i) == Some(&b'0') { 8 } else { 10 };
        }
    }
    let start = i;
    let limit = if signed {
        (i32::MAX as u32) + u32::from(negative)
    } else {
        u32::MAX
    };
    let mut bits = 0u32;
    let mut overflow = false;
    while let Some(&next) = s.get(i) {
        let n = digit(next);
        if n >= base {
            break;
        }
        if bits > (limit - n) / base {
            bits = limit;
            overflow = true;
        } else {
            bits = bits * base + n;
        }
        i += 1;
    }
    if negative && (!overflow || signed) {
        bits = bits.wrapping_neg();
    }
    Ok(Number {
        bits,
        end: if i == start { 0 } else { i },
        overflow,
    })
}

pub(super) fn convert(mem: &mut Space<'_>, api: Api, args: Arguments) -> Result<u64> {
    let [a, b, c, _] = args.registers;
    let s = mem.c_str(a, MAX_TRANSFER).ok_or(WinError::BadPointer)?;
    let base = if api == Api::Atoi { 10 } else { c as u32 };
    let number = parse(s, base, api != Api::Strtoul)?;
    if api != Api::Atoi && b != 0 {
        let addr = a + number.end as u64;
        mem.write(b, &addr.to_le_bytes()[..args.abi.width()])
            .ok_or(WinError::BadPointer)?;
    }
    if number.overflow {
        mem.write(mem.at(legacy::ERROR_NUMBER), &34u32.to_le_bytes())
            .ok_or(WinError::BadPointer)?;
    }
    Ok(u64::from(number.bits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_prefixes_base_and_saturation() {
        for (s, base, signed, bits, end, overflow) in [
            (" -0xFF!", 0, true, (-255i32) as u32, 6, false),
            ("077.8", 0, false, 63, 3, false),
            (" +", 10, true, 0, 0, false),
            ("0xg", 16, false, 0, 1, false),
            ("-2147483648", 10, true, 0x80000000, 11, false),
            ("2147483648", 10, true, 0x7fffffff, 10, true),
            ("-1", 10, false, u32::MAX, 2, false),
            ("-10000000000", 10, false, u32::MAX, 12, true),
            ("z", 36, false, 35, 1, false),
        ] {
            assert_eq!(
                parse(s.as_bytes(), base, signed),
                Ok(Number {
                    bits,
                    end,
                    overflow
                })
            );
        }
        assert!(parse(b"123", 99, true).is_err());
    }
}
