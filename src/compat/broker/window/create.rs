use super::{
    coordinate, edit, read_text, terminated, Abi, Api, Arguments, Callbacks, Control, ControlKind,
    Edit, Effect, Rect, Result, Space, Surface, WinError, Window, ATOM, CHILD, HWND, WS_DISABLED,
};
use crate::compat::memory::{PAGE, RUNTIME};

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;

impl Window {
    pub(super) fn register(&mut self, mem: &Space<'_>, api: Api, args: Arguments) -> Result<u64> {
        if self.procedure != 0 {
            return Err(WinError::Exists);
        }
        let addr = args.registers[0];
        let extended = matches!(api, Api::RegisterClassExA | Api::RegisterClassExW);
        let wide = matches!(api, Api::RegisterClassW | Api::RegisterClassExW);
        let (size, proc, name) = match (args.abi, extended) {
            (Abi::X64, true) => (80, 8, 64),
            (Abi::X64, false) => (72, 8, 64),
            (Abi::X86, true) => (48, 8, 40),
            (Abi::X86, false) => (40, 4, 36),
        };
        mem.read(addr, size).ok_or(WinError::BadPointer)?;
        if extended && mem.read_u32(addr) != Some(size as u32) {
            return Err(WinError::Parameter);
        }
        let target = args
            .abi
            .pointer(mem, addr + proc)
            .ok_or(WinError::BadPointer)?;
        if !mem.user_code(target) {
            return Err(WinError::BadPointer);
        }
        let name = args
            .abi
            .pointer(mem, addr + name)
            .ok_or(WinError::BadPointer)?;
        let class = terminated(mem, name, wide)?;
        if class.is_empty() {
            return Err(WinError::Parameter);
        }
        self.class = class;
        self.procedure = target;
        Ok(ATOM)
    }

    pub(super) fn create(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
        callbacks: &mut Callbacks,
    ) -> Result<Effect> {
        let wide = api == Api::CreateWindowExW;
        let mut v = [0; 12];
        for (i, p) in v.iter_mut().enumerate() {
            *p = args.argument(mem, i)?;
        }
        let [_, class, text, style, x, y, w, h, parent, menu, _, _] = v;
        let style = style as u32;
        let name = if class > 0xffff {
            terminated::<80>(mem, class, wide)?
        } else {
            Default::default()
        };
        if style & WS_CHILD != 0 {
            self.require_handle(parent)?;
            let mut value = read_text(mem, text, wide)?;
            let kind = if class == 0x80 || name.as_str().eq_ignore_ascii_case("button") {
                ControlKind::Button
            } else if class == 0x81 || name.as_str().eq_ignore_ascii_case("edit") {
                if style & edit::MULTILINE != 0 {
                    return Err(WinError::Parameter);
                }
                let mut field = Edit::new(wide);
                let initial = value;
                field.set(&mut value, style, initial.as_str())?;
                ControlKind::Edit(field)
            } else if class == 0x82 || name.as_str().eq_ignore_ascii_case("static") {
                ControlKind::Label
            } else {
                return Err(WinError::Missing);
            };
            let index = self
                .surface
                .controls
                .iter()
                .position(Option::is_none)
                .ok_or(WinError::TooMany)?;
            let rect = Rect::new(
                coordinate(x),
                coordinate(y),
                coordinate(w).max(0),
                coordinate(h).max(0),
            );
            self.surface.controls[index] = Some(Control {
                kind,
                style,
                id: menu as u32,
                rect,
                text: value,
                visible: style & WS_VISIBLE != 0,
            });
            self.surface.changed(Some(rect));
            return Ok(Effect::Return(CHILD + index as u64));
        }
        if self.created
            || parent != 0
            || self.procedure == 0
            || (class != ATOM && !self.class.as_str().eq_ignore_ascii_case(name.as_str()))
        {
            return Err(WinError::Parameter);
        }
        let title = read_text(mem, text, wide)?;
        let dimension = |value: u64, default: i32, min: i32| {
            if value as i32 <= 0 {
                default
            } else {
                (value as i32).clamp(min, 4096)
            }
        };
        let width = dimension(w, 640, 320);
        let height = dimension(h, 420, 210);
        let data = write_create(mem, args.abi, &v)?;
        *callbacks = Callbacks::create(mem, self.procedure, HWND, data)?;
        self.surface = Surface {
            width,
            height,
            title,
            revision: 1,
            disabled: style & WS_DISABLED != 0,
            focus: if style & (WS_VISIBLE | WS_DISABLED) == WS_VISIBLE {
                HWND
            } else {
                0
            },
            ..Default::default()
        };
        self.created = true;
        self.visible = style & WS_VISIBLE != 0;
        self.messages.invalidate();
        Ok(Effect::Callbacks)
    }
}

fn write_create(mem: &mut Space<'_>, abi: Abi, v: &[u64; 12]) -> Result<u64> {
    let mut buffer = [0; 80];
    let w = abi.width();
    for (i, idx) in [11, 10, 9, 8].into_iter().enumerate() {
        buffer[i * w..(i + 1) * w].copy_from_slice(&v[idx].to_le_bytes()[..w]);
    }
    for (i, idx) in [7, 6, 5, 4, 3].into_iter().enumerate() {
        let offset = w * 4 + i * 4;
        buffer[offset..offset + 4].copy_from_slice(&(v[idx] as u32).to_le_bytes());
    }
    let off = (w * 4 + 20).next_multiple_of(w);
    buffer[off..off + w].copy_from_slice(&v[2].to_le_bytes()[..w]);
    buffer[off + w..off + 2 * w].copy_from_slice(&v[1].to_le_bytes()[..w]);
    buffer[off + 2 * w..off + 2 * w + 4].copy_from_slice(&(v[0] as u32).to_le_bytes());
    let data = mem.at(RUNTIME + 2 * PAGE);
    mem.write(data, &buffer).ok_or(WinError::BadPointer)?;
    Ok(data)
}
