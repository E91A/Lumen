use super::{edit, read_text, text, Control, ControlKind, Edit, Result, Space, WinError, Window};

const WM_SETTEXT: u32 = 0x000c;
const WM_GETTEXT: u32 = 0x000d;
const WM_GETTEXTLENGTH: u32 = 0x000e;
const WM_CLEAR: u32 = 0x0303;
const BM_CLICK: u32 = 0x00f5;
const EM_GETSEL: u32 = 0x00b0;
const EM_SETSEL: u32 = 0x00b1;
const EM_GETMODIFY: u32 = 0x00b8;
const EM_SETMODIFY: u32 = 0x00b9;
const EM_GETLINECOUNT: u32 = 0x00ba;
const EM_REPLACESEL: u32 = 0x00c2;
const EM_SETLIMITTEXT: u32 = 0x00c5;
const EM_SETREADONLY: u32 = 0x00cf;
const EM_GETLIMITTEXT: u32 = 0x00d5;

fn selection(mem: &mut Space<'_>, field: Edit, value: &str, first: u64, last: u64) -> Result<u64> {
    let (a, b) = field.positions(value);
    if [first, last].iter().any(|&p| p != 0 && !mem.writable(p, 4)) {
        return Err(WinError::BadPointer);
    }
    for (p, n) in [(first, a), (last, b)] {
        if p != 0 {
            mem.write(p, &n.to_le_bytes()).ok_or(WinError::BadPointer)?;
        }
    }
    Ok(u64::from(a | (b << 16)))
}

struct Request {
    message: u32,
    w: u64,
    l: u64,
    wide: bool,
}

impl Request {
    fn apply(self, control: &mut Control, mem: &Space<'_>) -> Result<()> {
        let ControlKind::Edit(field) = &mut control.kind else {
            return Err(WinError::Parameter);
        };
        let Self {
            message,
            w,
            l,
            wide,
        } = self;
        match message {
            EM_SETSEL => field.select(control.text.as_str(), w as i32, l as i32),
            EM_SETMODIFY => field.modified = w != 0,
            EM_SETLIMITTEXT => {
                field.limit = if w == 0 {
                    edit::MAX_TEXT
                } else {
                    (w as usize).min(edit::MAX_TEXT)
                };
            }
            EM_SETREADONLY => {
                if w != 0 {
                    control.style |= edit::READ_ONLY;
                } else {
                    control.style &= !edit::READ_ONLY;
                }
            }
            EM_REPLACESEL | WM_CLEAR => {
                let value = if message == WM_CLEAR {
                    Default::default()
                } else {
                    read_text::<{ edit::MAX_TEXT }>(mem, l, wide)?
                };
                if !field.replace(&mut control.text, control.style, value.as_str()) {
                    return Err(WinError::Parameter);
                }
            }
            _ => return Err(WinError::Parameter),
        }
        Ok(())
    }
}

impl Window {
    pub(super) fn send(
        &mut self,
        mem: &mut Space<'_>,
        handle: u64,
        message: u32,
        w: u64,
        l: u64,
        wide: bool,
    ) -> Result<u64> {
        match message {
            WM_SETTEXT => return self.read_label(mem, handle, l, wide),
            WM_GETTEXT => return text::write(mem, l, w, self.text(handle)?, wide),
            WM_GETTEXTLENGTH => return Ok(edit::units(self.text(handle)?, wide) as u64),
            BM_CLICK => {
                self.click(handle, false)?;
                return Ok(0);
            }
            _ => (),
        }
        let child = self.child(handle)?;
        let ControlKind::Edit(field) = child.kind else {
            return Err(WinError::Parameter);
        };
        match message {
            EM_GETSEL => selection(mem, field, child.text.as_str(), w, l),
            EM_GETMODIFY => Ok(u64::from(field.modified)),
            EM_GETLINECOUNT => Ok(1),
            EM_GETLIMITTEXT => Ok(field.limit as u64),
            _ => {
                let request = Request {
                    message,
                    w,
                    l,
                    wide,
                };
                self.update(handle, |control| request.apply(control, mem))?;
                Ok(u64::from(message == EM_SETREADONLY))
            }
        }
    }
}
