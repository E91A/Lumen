use super::{Frame, Item, MAGIC, MAX_COMMANDS, MAX_FRAME, MAX_TITLE};
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct Mark {
    offset: usize,
    count: u16,
    raster: usize,
}

pub struct Builder {
    bytes: Vec<u8>,
    count: u16,
    raster: usize,
}
impl Builder {
    pub fn new(
        width: u16,
        height: u32,
        background: u32,
        editing: bool,
        title: &str,
    ) -> Option<Self> {
        if title.len() > MAX_TITLE {
            return None;
        }
        let mut bytes = Vec::with_capacity(4096);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&width.to_le_bytes());
        bytes.extend_from_slice(&height.to_le_bytes());
        bytes.extend_from_slice(&background.to_le_bytes());
        bytes.push(u8::from(editing));
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        let mut this = Self {
            bytes,
            count: 0,
            raster: 0,
        };
        this.text(title)?;
        Some(this)
    }

    pub fn set_focus(&mut self, node: u16) {
        self.bytes[17..19].copy_from_slice(&node.to_le_bytes());
    }

    fn text(&mut self, s: &str) -> Option<()> {
        if s.len() + 2 > MAX_FRAME.checked_sub(self.bytes.len())? {
            return None;
        }
        self.bytes
            .extend_from_slice(&u16::try_from(s.len()).ok()?.to_le_bytes());
        self.bytes.extend_from_slice(s.as_bytes());
        Some(())
    }

    pub fn push(&mut self, item: Item<'_>) -> Option<()> {
        if self.count as usize >= MAX_COMMANDS || self.bytes.len() > MAX_FRAME - 20 {
            return None;
        }
        let (tag, r) = match item {
            Item::Box { area, .. } => (1, area),
            Item::Text { area, .. } => (2, area),
            Item::Hit { area, .. } => (3, area),
            Item::Raster { area, .. } => (4, area),
            Item::Field { area, .. } => (5, area),
        };
        self.bytes.push(tag);
        self.bytes
            .extend_from_slice(&i16::try_from(r.x).ok()?.to_le_bytes());
        self.bytes.extend_from_slice(&r.y.to_le_bytes());
        self.bytes
            .extend_from_slice(&u16::try_from(r.w).ok()?.to_le_bytes());
        self.bytes
            .extend_from_slice(&u16::try_from(r.h).ok()?.to_le_bytes());
        match item {
            Item::Box { color, radius, .. } => {
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(radius);
            }
            Item::Text {
                color, font, label, ..
            } => {
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(font);
                self.text(label)?;
            }
            Item::Field {
                node,
                start,
                color,
                font,
                label,
                ..
            } => {
                self.bytes.extend_from_slice(&node.to_le_bytes());
                self.bytes.extend_from_slice(&start.to_le_bytes());
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(font);
                self.text(label)?;
            }
            Item::Hit { node, url, .. } => {
                self.bytes.extend_from_slice(&node.to_le_bytes());
                self.text(url)?;
            }
            Item::Raster {
                width,
                height,
                rgba,
                ..
            } => {
                if super::raster_bytes(width, height)? != rgba.len()
                    || self.raster + rgba.len() > super::MAX_RASTER_BYTES
                    || self.bytes.len() + 4 + rgba.len() > MAX_FRAME
                {
                    return None;
                }
                self.raster += rgba.len();
                self.bytes.extend_from_slice(&width.to_le_bytes());
                self.bytes.extend_from_slice(&height.to_le_bytes());
                self.bytes.extend_from_slice(rgba);
            }
        }
        self.count += 1;
        Some(())
    }

    pub fn raster_remaining(&self) -> usize {
        super::MAX_RASTER_BYTES - self.raster
    }

    pub fn mark(&self) -> Mark {
        Mark {
            offset: self.bytes.len(),
            count: self.count,
            raster: self.raster,
        }
    }

    pub fn replace(
        &mut self,
        begin: Mark,
        end: &mut Mark,
        draw: impl FnOnce(&mut Self) -> Option<()>,
    ) -> Option<()> {
        if begin.offset > end.offset
            || end.offset > self.bytes.len()
            || begin.count > end.count
            || end.count > self.count
            || begin.raster != end.raster
            || end.raster > self.raster
        {
            return None;
        }
        let mut part = Self::new(1, 1, 0, false, "")?;
        let header = part.bytes.len();
        draw(&mut part)?;
        if part.raster != 0 {
            return None;
        }
        let bytes = &part.bytes[header..];
        let count = self.count - (end.count - begin.count) + part.count;
        let size = self.bytes.len() - (end.offset - begin.offset) + bytes.len();
        if usize::from(count) > MAX_COMMANDS
            || size > MAX_FRAME
            || size.saturating_sub(self.raster) > super::MAX_COMMAND_BYTES
        {
            return None;
        }
        self.bytes
            .splice(begin.offset..end.offset, bytes.iter().copied());
        self.count = count;
        end.offset = begin.offset + bytes.len();
        end.count = begin.count + part.count;
        Some(())
    }

    pub fn checked(&mut self) -> Option<&[u8]> {
        self.bytes[15..17].copy_from_slice(&self.count.to_le_bytes());
        Frame::parse(&self.bytes)?;
        Some(&self.bytes)
    }

    pub fn finish(mut self) -> Option<Vec<u8>> {
        self.checked()?;
        Some(self.bytes)
    }
}
