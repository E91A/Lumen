use super::{
    coordinate, terminated, Abi, Api, Arguments, Line, Rect, Result, Space, Text, WinError, Window,
};

const HDC: u64 = 0x30001;

#[derive(Default)]
pub(super) struct Context {
    address: Option<u64>,
    color: Option<u32>,
    mode: u32,
    previous: Rect,
}

impl Window {
    pub(super) fn paint(&mut self, mem: &mut Space<'_>, api: Api, args: Arguments) -> Result<u64> {
        use Api::*;
        let [a, b, c, d] = args.registers;
        if api == BeginPaint {
            self.require_handle(a)?;
            if self.dc.address.is_some() {
                return Err(WinError::Busy);
            }
            let (size, offset) = if args.abi == Abi::X64 {
                (72, 12)
            } else {
                (64, 8)
            };
            let mut paint = [0; 72];
            let client = self.surface.client();
            paint[..8].copy_from_slice(&HDC.to_le_bytes());
            paint[offset + 8..offset + 12].copy_from_slice(&client.w.to_le_bytes());
            paint[offset + 12..offset + 16].copy_from_slice(&client.h.to_le_bytes());
            mem.write(b, &paint[..size]).ok_or(WinError::BadPointer)?;
            let previous = self
                .surface
                .painting
                .iter()
                .flatten()
                .fold(Rect::default(), |r, line| r.union(line.rect));
            self.dc = Context {
                address: Some(b),
                color: None,
                mode: 2,
                previous,
            };
            self.surface.painting.fill(None);
            return Ok(HDC);
        }
        if api == EndPaint {
            self.require_handle(a)?;
            if self.dc.address != Some(b) {
                return Err(WinError::Handle);
            }
            let area = self
                .surface
                .painting
                .iter()
                .flatten()
                .fold(self.dc.previous, |r, line| r.union(line.rect));
            self.dc = Context::default();
            self.surface.changed(Some(area));
            return Ok(1);
        }
        if a != HDC || self.dc.address.is_none() {
            return Err(WinError::Handle);
        }
        let line = match api {
            SetBkMode if matches!(b as u32, 1 | 2) => {
                return Ok(core::mem::replace(&mut self.dc.mode, b as u32).into())
            }
            SetTextColor => {
                let old = self.dc.color.replace((b as u32) & 0x00ff_ffff);
                return Ok(old.unwrap_or(0).into());
            }
            DrawTextA | DrawTextW => {
                let flags = args.fifth(mem)? as u32;

                if flags & (0x400 | 0x10000) != 0 {
                    return Err(WinError::Parameter);
                }
                let text = read_span(mem, b, c as i32, api == DrawTextW)?;
                let rect = read_rect(mem, d)?;
                Line {
                    rect,
                    text,
                    flags,
                    color: self.dc.color,
                }
            }
            TextOutA | TextOutW => {
                let count = args.fifth(mem)? as i32;
                if count < 0 {
                    return Err(WinError::Parameter);
                }
                let text = read_span(mem, d, count, api == TextOutW)?;
                let rect = Rect::new(coordinate(b), coordinate(c), 32768, 22);
                Line {
                    rect,
                    text,
                    flags: 0,
                    color: self.dc.color,
                }
            }
            _ => return Err(WinError::Parameter),
        };
        let empty = self
            .surface
            .painting
            .iter_mut()
            .find(|line| line.is_none())
            .ok_or(WinError::NoMemory)?;
        *empty = Some(line);
        Ok(if matches!(api, DrawTextA | DrawTextW) {
            20
        } else {
            1
        })
    }
}

fn read_rect(mem: &Space<'_>, addr: u64) -> Result<Rect> {
    mem.read(addr, 16).ok_or(WinError::BadPointer)?;
    let edge = |offset| {
        mem.read_u32(addr + offset)
            .map(|v| coordinate(v.into()))
            .ok_or(WinError::BadPointer)
    };
    let (left, top) = (edge(0)?, edge(4)?);
    Ok(Rect::new(
        left,
        top,
        (edge(8)? - left).max(0),
        (edge(12)? - top).max(0),
    ))
}

fn read_span(mem: &Space<'_>, addr: u64, count: i32, wide: bool) -> Result<Text<192>> {
    if count == -1 {
        return terminated(mem, addr, wide);
    }
    if !(0..=192).contains(&count) {
        return Err(WinError::Parameter);
    }
    let bytes = mem
        .read(addr, count as usize * if wide { 2 } else { 1 })
        .ok_or(WinError::BadPointer)?;
    if !wide {
        return Ok(Text::from_str_lossy(
            core::str::from_utf8(bytes).map_err(|_| WinError::Parameter)?,
        ));
    }
    let mut out = Text::new();
    let units = bytes
        .chunks_exact(2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]));
    for unit in char::decode_utf16(units) {
        if !out.push(unit.unwrap_or(char::REPLACEMENT_CHARACTER)) {
            return Err(WinError::Parameter);
        }
    }
    Ok(out)
}
