use super::{
    edit, text, Api, Arguments, Result, Space, WinError, Window, CHILD, HWND, WS_DISABLED,
};

impl Window {
    fn item(&self, parent: u64, id: u64) -> Result<u64> {
        self.require_handle(parent)?;
        self.surface
            .controls
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|child| child.id == id as u32))
            .map(|index| CHILD + index as u64)
            .ok_or(WinError::Handle)
    }

    fn enable(&mut self, handle: u64, value: bool) -> Result<u64> {
        let was_disabled = if handle == HWND {
            self.require_handle(handle)?;
            let old = core::mem::replace(&mut self.surface.disabled, !value);
            if old == value {
                self.surface.changed(None);
            }
            old
        } else {
            let old = !self.child(handle)?.enabled();
            self.update(handle, |child| {
                if value {
                    child.style &= !WS_DISABLED;
                } else {
                    child.style |= WS_DISABLED;
                }
                Ok(())
            })?;
            old
        };
        if !value && (handle == HWND || self.surface.focus == handle) {
            self.focus(if self.surface.disabled { 0 } else { HWND })?;
        }
        Ok(u64::from(was_disabled))
    }

    pub(super) fn control(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
    ) -> Result<u64> {
        use Api::*;
        let [a, b, c, d] = args.registers;
        let wide = matches!(
            api,
            GetWindowTextW
                | SetWindowTextW
                | GetWindowTextLengthW
                | GetDlgItemTextW
                | SetDlgItemTextW
                | SendMessageW
                | SendDlgItemMessageW
        );
        match api {
            GetWindowTextA | GetWindowTextW => text::write(mem, b, c, self.text(a)?, wide),
            GetWindowTextLengthA | GetWindowTextLengthW => {
                Ok(edit::units(self.text(a)?, wide) as u64)
            }
            SetWindowTextA | SetWindowTextW => self.read_label(mem, a, b, wide),
            GetDlgItem => self.item(a, b),
            GetDlgCtrlID => Ok(u64::from(self.child(a)?.id)),
            GetParent if a == HWND => {
                self.require_handle(a)?;
                Ok(0)
            }
            GetParent => {
                self.child(a)?;
                Ok(HWND)
            }
            SetDlgItemTextA | SetDlgItemTextW => self.read_label(mem, self.item(a, b)?, c, wide),
            GetDlgItemTextA | GetDlgItemTextW => {
                text::write(mem, c, d, self.text(self.item(a, b)?)?, wide)
            }
            GetDlgItemInt => text::integer(mem, self.text(self.item(a, b)?)?, c, d as u32 != 0),
            SetDlgItemInt => {
                let value = if d as u32 != 0 {
                    crate::text!(128, "{}", c as i32)
                } else {
                    crate::text!(128, "{}", c as u32)
                };
                self.set_text(self.item(a, b)?, value)
            }
            GetFocus => Ok(self.surface.focus),
            SetFocus => self.focus(a),
            IsWindow => Ok(u64::from(
                self.created && (a == HWND || self.child(a).is_ok()),
            )),
            IsWindowVisible => Ok(u64::from(
                self.visible && (a == HWND || self.child(a)?.visible),
            )),
            IsWindowEnabled => {
                let active = if a == HWND {
                    self.require_handle(a)?;
                    !self.surface.disabled
                } else {
                    self.child(a)?.enabled()
                };
                Ok(u64::from(active))
            }
            EnableWindow => self.enable(a, b as u32 != 0),
            SendMessageA | SendMessageW => self.send(mem, a, b as u32, c, d, wide),
            SendDlgItemMessageA | SendDlgItemMessageW => {
                let handle = self.item(a, b)?;
                let l = args.argument(mem, 4)?;
                self.send(mem, handle, c as u32, d, l, wide)
            }
            _ => Err(WinError::Parameter),
        }
    }
}
