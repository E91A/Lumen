use super::{
    Control, ControlKind, Input, Key, Message, Result, Surface, WinError, Window, CHILD, HWND,
    WM_CLOSE, WM_COMMAND, WM_KEYDOWN, WS_DISABLED,
};

const WS_TABSTOP: u32 = 0x0001_0000;
const EN_SETFOCUS: u16 = 0x0100;
const EN_KILLFOCUS: u16 = 0x0200;
const EN_CHANGE: u16 = 0x0300;

impl Control {
    pub fn enabled(&self) -> bool {
        self.style & WS_DISABLED == 0
    }

    pub fn masked(&self) -> bool {
        matches!(self.kind, ControlKind::Edit(_)) && self.style & super::edit::PASSWORD != 0
    }

    fn accepts_focus(&self) -> bool {
        self.visible && self.enabled() && self.kind != ControlKind::Label
    }
}

impl Surface {
    pub fn focused(&self, index: usize) -> bool {
        index < self.controls.len() && self.focus == CHILD + index as u64
    }

    fn button(&self) -> Option<u64> {
        self.controls.iter().enumerate().find_map(|(i, item)| {
            let button = item.as_ref()?;
            (button.kind == ControlKind::Button
                && button.accepts_focus()
                && button.style & 0xf == 1)
                .then_some(CHILD + i as u64)
        })
    }

    fn tab_stop(&self, backwards: bool) -> Option<u64> {
        let n = self.controls.len();
        let start = self
            .focus
            .checked_sub(CHILD)
            .map_or(if backwards { 0 } else { n - 1 }, |i| i as usize);
        (1..=n).find_map(|step| {
            let index = (start + if backwards { n - step } else { step }) % n;
            let item = self.controls[index].as_ref()?;
            (item.accepts_focus() && item.style & WS_TABSTOP != 0).then_some(CHILD + index as u64)
        })
    }
}

impl Window {
    fn notify(&mut self, handle: u64, id: u32, code: u16) {
        let command = (u64::from(code) << 16) | u64::from(id & 0xffff);
        self.messages
            .enqueue(Message::new(WM_COMMAND, command, handle));
    }

    fn focus_change(&mut self, handle: u64, code: u16) {
        if let Ok(child) = self.child(handle) {
            let (id, kind, rect) = (child.id, child.kind, child.rect);
            self.surface.changed(Some(rect));
            if matches!(kind, ControlKind::Edit(_)) {
                self.notify(handle, id, code);
            }
        }
    }

    pub(super) fn focus(&mut self, handle: u64) -> Result<u64> {
        if handle != 0 {
            if self.surface.disabled {
                return Err(WinError::Denied);
            }
            if handle == HWND {
                self.require_handle(handle)?;
            } else if !self.child(handle)?.accepts_focus() {
                return Err(WinError::Denied);
            }
        }
        let previous = core::mem::replace(&mut self.surface.focus, handle);
        if handle != previous {
            self.focus_change(previous, EN_KILLFOCUS);
            self.focus_change(handle, EN_SETFOCUS);
        }
        Ok(previous)
    }

    pub(super) fn update(
        &mut self,
        handle: u64,
        change: impl FnOnce(&mut Control) -> Result<()>,
    ) -> Result<()> {
        let child = self.child(handle)?;
        let mut next = *child;
        change(&mut next)?;
        if *child != next {
            let changed = child.text != next.text && matches!(next.kind, ControlKind::Edit(_));
            *child = next;
            self.surface.changed(Some(next.rect));
            if changed {
                self.notify(handle, next.id, EN_CHANGE);
            }
        }
        Ok(())
    }

    pub(super) fn click(&mut self, handle: u64, focus: bool) -> Result<()> {
        if self.surface.disabled {
            return Err(WinError::Denied);
        }
        let button = self.child(handle)?;
        if button.kind != ControlKind::Button || !button.accepts_focus() {
            return Err(WinError::Parameter);
        }
        let id = button.id;
        if focus {
            self.focus(handle)?;
        }
        self.notify(handle, id, 0);
        Ok(())
    }

    fn type_key(&mut self, key: Key, shift: bool) -> Result<()> {
        let handle = self.surface.focus;
        let kind = self.child(handle).ok().map(|control| control.kind);
        if key == Key::Tab {
            if let Some(next) = self.surface.tab_stop(shift) {
                self.focus(next)?;
                return Ok(());
            }
        }
        if matches!(key, Key::Char(' ') | Key::Enter) && kind == Some(ControlKind::Button) {
            return self.click(handle, false);
        }
        if key == Key::Enter && matches!(kind, Some(ControlKind::Edit(_))) {
            if let Some(button) = self.surface.button() {
                return self.click(button, false);
            }
        }
        if matches!(kind, Some(ControlKind::Edit(_)))
            && !matches!(key, Key::Enter | Key::Escape | Key::Tab)
        {
            return self.update(handle, |control| {
                if let ControlKind::Edit(edit) = &mut control.kind {
                    edit.input(&mut control.text, control.style, key, shift);
                }
                Ok(())
            });
        }
        let ch = match key {
            Key::Char(c) => c,
            Key::Enter => '\r',
            Key::Backspace => '\x08',
            Key::Escape => '\x1b',
            Key::Tab => '\t',
            _ => {
                let code = match key {
                    Key::End => 0x23,
                    Key::Home => 0x24,
                    Key::Left => 0x25,
                    Key::Up => 0x26,
                    Key::Right => 0x27,
                    Key::Down => 0x28,
                    Key::Delete => 0x2e,
                    _ => return Ok(()),
                };
                self.messages.enqueue(Message::new(WM_KEYDOWN, code, 1));
                return Ok(());
            }
        };
        self.messages
            .character(u64::from(ch.to_ascii_uppercase() as u32), ch);
        Ok(())
    }

    pub fn input(&mut self, event: Input) {
        if !self.visible || (self.surface.disabled && event != Input::Close) {
            return;
        }
        match event {
            Input::Click(i) if i < self.surface.controls.len() => {
                let _ = self.click(CHILD + i as u64, true);
            }
            Input::Place(i, at) if i < self.surface.controls.len() => {
                let handle = CHILD + i as u64;
                if !matches!(
                    self.surface.controls[i],
                    Some(Control {
                        kind: ControlKind::Edit(_),
                        ..
                    })
                ) || self.focus(handle).is_err()
                {
                    return;
                }
                let _ = self.update(handle, |control| {
                    if let ControlKind::Edit(edit) = &mut control.kind {
                        edit.place(control.text.as_str(), at);
                    }
                    Ok(())
                });
            }
            Input::Click(_) | Input::Place(..) => (),
            Input::SelectAll => {
                let _ = self.update(self.surface.focus, |control| {
                    if let ControlKind::Edit(edit) = &mut control.kind {
                        edit.select(control.text.as_str(), 0, -1);
                    }
                    Ok(())
                });
            }
            Input::Key(key, shift) => {
                let _ = self.type_key(key, shift);
            }
            Input::Character(ch) => {
                let key = match ch {
                    '\r' => Key::Enter,
                    '\x08' => Key::Backspace,
                    '\t' => Key::Tab,
                    '\x1b' => Key::Escape,
                    _ => Key::Char(ch),
                };
                let _ = self.type_key(key, false);
            }
            Input::Close => self.messages.enqueue(Message::new(WM_CLOSE, 0, 0)),
        }
    }
}
