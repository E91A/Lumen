use super::{Arena, Failure, PageInput};
use crate::hal::arena::PAGE;
use lumen::{fixed::Text, input::Key, text};

#[derive(Default)]
pub(super) struct Inbox {
    data: Option<&'static mut [u8]>,
    length: usize,
    deferrals: u8,
}

impl Inbox {
    pub fn put(&mut self, arena: &mut Arena, header: &str, body: &[u8]) -> Result<(), Failure> {
        let len = body
            .len()
            .checked_add(header.len())
            .ok_or(Failure::Memory)?;
        if len > lumen_page_wire::MAX_INPUT || len == 0 || self.data.is_some() {
            return Err(Failure::Protocol);
        }
        let buf = arena
            .scratch(len.next_multiple_of(PAGE))
            .ok_or(Failure::Memory)?;
        buf[..header.len()].copy_from_slice(header.as_bytes());
        buf[header.len()..len].copy_from_slice(body);
        self.data = Some(buf);
        self.length = len;
        self.deferrals = 2;
        Ok(())
    }

    pub fn capacity(&self) -> usize {
        self.data.as_deref().map_or(0, <[u8]>::len)
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        Some(&self.data.as_deref()?[..self.length])
    }

    pub fn next(&mut self, input_pending: bool) -> Option<&[u8]> {
        if input_pending && self.deferrals > 0 {
            self.deferrals -= 1;
            return None;
        }
        self.deferrals = 0;
        self.bytes()
    }

    pub fn clear(&mut self, arena: &mut Arena) {
        if let Some(data) = self.data.take() {
            arena.release(data);
        }
        self.length = 0;
        self.deferrals = 0;
    }
}

pub(super) fn encode(event: PageInput) -> Text<48> {
    match event {
        PageInput::Click(node, Some(at), p) => {
            text!(48, "CLICK\t{}\t{}\t{}\t{}", node, at, p.x, p.y)
        }
        PageInput::Click(node, None, p) => text!(48, "CLICK\t{}\t\t{}\t{}", node, p.x, p.y),
        PageInput::Hover(node, p) => text!(48, "HOVER\t{}\t{}\t{}", node, p.x, p.y),
        PageInput::Blur => Text::from_str_lossy("BLUR"),
        PageInput::Key(s) => {
            let modifiers = u8::from(s.shift)
                | u8::from(s.ctrl) << 1
                | u8::from(s.press.repeat) << 2
                | u8::from(s.press.caps_lock) << 3;
            match s.key {
                Key::Char(c) => text!(48, "KEY\t{}\t{}\n{}", modifiers, s.press.scan, c),
                key => text!(48, "KEY\t{}\t{}\n{:?}", modifiers, s.press.scan, key),
            }
        }
    }
}
