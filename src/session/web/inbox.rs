use super::{Arena, Failure, PageInput};
use crate::hal::arena::PAGE;
use lumen::{fixed::Text, input::Key, text};

#[derive(Default)]
pub(super) struct Inbox {
    data: Option<&'static mut [u8]>,
    length: usize,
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
        Ok(())
    }

    pub fn capacity(&self) -> usize {
        self.data.as_deref().map_or(0, <[u8]>::len)
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        Some(&self.data.as_deref()?[..self.length])
    }

    pub fn clear(&mut self, arena: &mut Arena) {
        if let Some(data) = self.data.take() {
            arena.release(data);
        }
        self.length = 0;
    }
}

pub(super) fn encode(event: PageInput) -> Text<48> {
    match event {
        PageInput::Click(node, Some(at)) => text!(48, "CLICK\t{}\t{}", node, at),
        PageInput::Click(node, None) => text!(48, "CLICK\t{}", node),
        PageInput::Hover(node) => text!(48, "HOVER\t{}", node),
        PageInput::Blur => Text::from_str_lossy("BLUR"),
        PageInput::Key(s) => {
            let modifiers = u8::from(s.shift) | u8::from(s.ctrl) << 1;
            match s.key {
                Key::Char(c) => text!(48, "KEY\t{}\n{}", modifiers, c),
                key => text!(48, "KEY\t{}\n{:?}", modifiers, key),
            }
        }
    }
}
