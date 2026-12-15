use super::edit::MAX_TEXT;
use super::{read_text, ControlKind, Result, Space, Text, WinError, Window, HWND};

pub(super) fn write(
    mem: &mut Space<'_>,
    addr: u64,
    cap: u64,
    value: &str,
    wide: bool,
) -> Result<u64> {
    let capacity = cap as i32;
    if capacity <= 0 {
        return Ok(0);
    }
    let allowed = (capacity as usize - 1).min(MAX_TEXT);
    let mut buffer = [0u8; 2 * (MAX_TEXT + 1)];
    let mut count = 0;
    let width = if wide { 2 } else { 1 };
    if wide {
        for ch in value.chars() {
            if count + ch.len_utf16() > allowed {
                break;
            }
            for &mut unit in ch.encode_utf16(&mut [0; 2]) {
                buffer[count * 2..count * 2 + 2].copy_from_slice(&unit.to_le_bytes());
                count += 1;
            }
        }
    } else {
        count = allowed.min(value.len());
        while !value.is_char_boundary(count) {
            count -= 1;
        }
        buffer[..count].copy_from_slice(&value.as_bytes()[..count]);
    }
    mem.write(addr, &buffer[..(count + 1) * width])
        .ok_or(WinError::BadPointer)?;
    Ok(count as u64)
}

fn number(value: &str, signed: bool) -> Option<u32> {
    let value = value.trim_start_matches([' ', '\t']);
    let sign = usize::from(signed && value.starts_with('-'));
    let digits = value[sign..].bytes().take_while(u8::is_ascii_digit).count();
    let prefix = &value[..sign + digits];
    if signed {
        prefix.parse::<i32>().ok().map(|n| n as u32)
    } else {
        prefix.parse().ok()
    }
}

pub(super) fn integer(
    mem: &mut Space<'_>,
    value: &str,
    translated: u64,
    signed: bool,
) -> Result<u64> {
    let result = number(value, signed);
    if translated != 0 {
        mem.write(translated, &u32::from(result.is_some()).to_le_bytes())
            .ok_or(WinError::BadPointer)?;
    }
    Ok(u64::from(result.unwrap_or(0)))
}

impl Window {
    pub(super) fn text(&mut self, handle: u64) -> Result<&str> {
        if handle == HWND {
            self.require_handle(handle)?;
            Ok(self.surface.title.as_str())
        } else {
            Ok(self.child(handle)?.text.as_str())
        }
    }

    pub(super) fn set_text(&mut self, handle: u64, value: Text<MAX_TEXT>) -> Result<u64> {
        self.update(handle, |control| {
            if let ControlKind::Edit(edit) = &mut control.kind {
                edit.set(&mut control.text, control.style, value.as_str())?;
            } else {
                control.text = value;
            }
            Ok(())
        })?;
        Ok(1)
    }

    pub(super) fn read_label(
        &mut self,
        mem: &Space<'_>,
        handle: u64,
        address: u64,
        wide: bool,
    ) -> Result<u64> {
        if handle == HWND {
            self.require_handle(handle)?;
            let value = read_text(mem, address, wide)?;
            if self.surface.title != value {
                self.surface.title = value;
                self.surface.changed(None);
            }
            Ok(1)
        } else {
            self.child(handle)?;
            self.set_text(handle, read_text(mem, address, wide)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_prefix_and_overflow() {
        assert_eq!(number("  -2147483648 px", true), Some(0x80000000));
        assert_eq!(number(" 4294967295.2", false), Some(u32::MAX));
        assert_eq!(number("0", false), Some(0));
        assert_eq!(number("-1", false), None);
        assert_eq!(number("4294967296", false), None);
        assert_eq!(number("2147483648", true), None);
        assert_eq!(number("-2147483649", true), None);
        assert_eq!(number(" -", true), None);
        assert_eq!(number("", false), None);
        assert_eq!(number("é9", false), None);
    }
}
