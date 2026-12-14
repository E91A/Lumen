mod changes;
mod create;
pub use changes::Changes;
mod messages;
mod paint;
#[cfg(test)]
mod tests;
mod timers;

use super::{callbacks::Callbacks, strings::terminated, Arguments, Effect, Result, WinError};
use crate::{
    compat::{abi::Abi, api::Api, memory::Space},
    fixed::Text,
    ui::Rect,
};
use messages::{Message, Messages};

const HWND: u64 = 0x10001;
const CHILD: u64 = 0x20001;
const ATOM: u64 = 0xc001;
const WM_DESTROY: u32 = 2;
const WM_PAINT: u32 = 15;
const WM_CLOSE: u32 = 16;
const WM_QUIT: u32 = 18;
const WM_KEYDOWN: u32 = 0x100;
const WM_CHAR: u32 = 0x102;
const WM_COMMAND: u32 = 0x111;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Click(usize),
    Character(char),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    id: u16,
    pub button: bool,
    pub style: u32,
    pub rect: Rect,
    pub text: Text<128>,
    pub visible: bool,
}

#[derive(Clone, Copy)]
pub struct Line {
    pub rect: Rect,
    pub color: Option<u32>,
    pub text: Text<192>,
    pub flags: u32,
}

#[derive(Default)]
pub struct Surface {
    pub title: Text<96>,
    pub width: i32,
    pub height: i32,
    pub controls: [Option<Control>; 16],
    pub painting: [Option<Line>; 32],
    pub revision: u64,
    pub changes: Changes,
}

impl Surface {
    fn client(&self) -> Rect {
        Rect::new(0, 0, (self.width - 2).max(0), (self.height - 55).max(0))
    }
}

#[derive(Default)]
pub struct Window {
    class: Text<80>,
    procedure: u64,
    created: bool,
    visible: bool,
    surface: Surface,
    messages: Messages,
    dc: paint::Context,
}

#[derive(Debug)]
pub struct InvalidMessageBuffer;

impl Window {
    pub fn surface(&self) -> Option<&Surface> {
        self.visible.then_some(&self.surface)
    }

    pub fn input(&mut self, event: Input) {
        if !self.visible {
            return;
        }
        let message = match event {
            Input::Click(index) => {
                let Some(Some(control)) = self.surface.controls.get(index) else {
                    return;
                };
                if !control.button || !control.visible || control.style & 0x0800_0000 != 0 {
                    return;
                }
                Message::new(WM_COMMAND, u64::from(control.id), CHILD + index as u64)
            }
            Input::Character(ch) => {
                let key = u64::from(ch.to_ascii_uppercase() as u32);

                self.messages.character(key, ch);
                return;
            }
            Input::Close => Message::new(WM_CLOSE, 0, 0),
        };
        self.messages.enqueue(message);
    }

    pub fn wake(
        &mut self,
        mem: &mut Space<'_>,
        ms: u64,
    ) -> core::result::Result<Option<u64>, InvalidMessageBuffer> {
        self.messages
            .wake(mem, ms)
            .map_err(|_| InvalidMessageBuffer)
    }

    fn require_handle(&self, handle: u64) -> Result<()> {
        if handle == HWND && self.created {
            Ok(())
        } else {
            Err(WinError::Handle)
        }
    }

    fn child(&mut self, handle: u64) -> Result<&mut Control> {
        let index = handle.checked_sub(CHILD).ok_or(WinError::Handle)?;
        self.surface
            .controls
            .get_mut(index as usize)
            .and_then(Option::as_mut)
            .ok_or(WinError::Handle)
    }

    fn destroy(&mut self) {
        self.visible = false;
        self.messages.timers = Default::default();
        self.messages.enqueue(Message::new(WM_DESTROY, 0, 0));
    }

    pub(super) fn call(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
        ms: u64,
        callbacks: &mut Callbacks,
    ) -> Result<Effect> {
        use Api::*;
        let [a, b, c, d] = args.registers;
        let result = match api {
            RegisterClassA | RegisterClassW | RegisterClassExA | RegisterClassExW => {
                self.register(mem, api, args)?
            }
            CreateWindowExA | CreateWindowExW => return self.create(mem, api, args, callbacks),
            SetWindowTextA | SetWindowTextW => {
                let wide = api == SetWindowTextW;
                if a == HWND {
                    self.require_handle(a)?;
                    let value = read_text(mem, b, wide)?;
                    if value != self.surface.title {
                        self.surface.title = value;
                        self.surface.changed(None);
                    }
                } else {
                    let control = self.child(a)?;
                    let value = read_text(mem, b, wide)?;
                    if value != control.text {
                        control.text = value;
                        let rect = control.rect;
                        self.surface.changed(Some(rect));
                    }
                }
                1
            }
            ShowWindow => {
                let value = b as i32 != 0;
                let old = if a == HWND {
                    self.require_handle(a)?;
                    if value && !self.visible {
                        self.messages.invalidate();
                    }
                    core::mem::replace(&mut self.visible, value)
                } else {
                    core::mem::replace(&mut self.child(a)?.visible, value)
                };
                if old != value {
                    let dirty = if a == HWND {
                        None
                    } else {
                        Some(self.child(a)?.rect)
                    };
                    self.surface.changed(dirty);
                }
                u64::from(old)
            }
            SetTimer => {
                self.require_handle(a)?;
                if d != 0 {
                    return Err(WinError::Parameter);
                }
                self.messages.timers.set(b, c as u32, ms)?
            }
            KillTimer => {
                self.require_handle(a)?;
                self.messages.timers.kill(b)?;
                1
            }
            UpdateWindow => {
                self.require_handle(a)?;
                if self.messages.take_paint() {
                    *callbacks = Callbacks::window(
                        mem,
                        self.procedure,
                        [a, WM_PAINT.into(), 0, 0],
                        Some(1),
                    )?;
                    return Ok(Effect::Callbacks);
                }
                1
            }
            InvalidateRect => {
                self.require_handle(a)?;
                if b != 0 {
                    mem.read(b, 16).ok_or(WinError::BadPointer)?;
                }
                self.messages.invalidate();
                1
            }
            GetClientRect => {
                let bounds = if a == HWND {
                    self.require_handle(a)?;
                    self.surface.client()
                } else {
                    self.child(a)?.rect
                };
                let mut rect = [0u8; 16];
                rect[8..12].copy_from_slice(&bounds.w.to_le_bytes());
                rect[12..].copy_from_slice(&bounds.h.to_le_bytes());
                mem.write(b, &rect).ok_or(WinError::BadPointer)?;
                1
            }
            DestroyWindow => {
                self.require_handle(a)?;
                self.destroy();
                1
            }
            DefWindowProcA | DefWindowProcW => {
                self.require_handle(a)?;
                match b as u32 {
                    0x81 => 1,
                    WM_CLOSE => {
                        self.destroy();
                        0
                    }
                    _ => 0,
                }
            }
            GetMessageA | GetMessageW => {
                if b != 0 {
                    self.require_handle(b)?;
                }
                if c as u32 != 0 || d as u32 != 0 {
                    return Err(WinError::Parameter);
                }
                return self.messages.receive(mem, a, args.abi, ms);
            }
            TranslateMessage => {
                let message = Message::read(mem, args.abi, a)?;
                u64::from(self.messages.translate(message))
            }
            DispatchMessageA | DispatchMessageW => {
                let message = Message::read(mem, args.abi, a)?;
                if message.id == WM_QUIT {
                    return Ok(Effect::Return(0));
                }
                self.require_handle(message.hwnd)?;
                *callbacks = Callbacks::window(
                    mem,
                    self.procedure,
                    [message.hwnd, message.id.into(), message.w, message.l],
                    None,
                )?;
                return Ok(Effect::Callbacks);
            }
            PostQuitMessage => {
                self.messages
                    .enqueue(Message::new(WM_QUIT, a as u32 as u64, 0));
                0
            }
            _ => self.paint(mem, api, args)?,
        };
        Ok(Effect::Return(result))
    }
}

fn read_text<const N: usize>(mem: &Space<'_>, address: u64, wide: bool) -> Result<Text<N>> {
    if address == 0 {
        Ok(Text::new())
    } else {
        terminated(mem, address, wide)
    }
}

fn coordinate(value: u64) -> i32 {
    (value as i32).clamp(-32768, 32767)
}
