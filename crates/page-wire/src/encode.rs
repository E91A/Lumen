use super::{
    budget::RasterBudget, Bounds, Frame, Item, DOCUMENT, MAGIC, MAX_COMMANDS, MAX_FRAME, MAX_TITLE,
};
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct Mark {
    offset: usize,
    count: u16,
    raster: usize,
    layer: u8,
}

pub struct Builder {
    bytes: Vec<u8>,
    count: u16,
    raster: usize,
    scaled: RasterBudget,
    layer: u8,
    exhausted: bool,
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
            scaled: RasterBudget::new(),
            layer: DOCUMENT,
            exhausted: false,
        };
        this.text(title)?;
        Some(this)
    }

    pub fn block_password(&mut self) {
        self.bytes[14] |= 2;
    }

    pub fn mark_partial(&mut self) {
        self.bytes[14] |= 4;
    }

    pub fn set_focus(&mut self, node: u16) {
        self.bytes[17..19].copy_from_slice(&node.to_le_bytes());
    }

    fn room(&mut self, commands: usize, bytes: usize) -> Option<()> {
        if self.count as usize + commands > MAX_COMMANDS || bytes > MAX_FRAME - self.bytes.len() {
            self.exhausted = true;
            return None;
        }
        Some(())
    }

    fn text(&mut self, s: &str) -> Option<()> {
        self.room(0, s.len() + 2)?;
        self.bytes
            .extend_from_slice(&u16::try_from(s.len()).ok()?.to_le_bytes());
        self.bytes.extend_from_slice(s.as_bytes());
        Some(())
    }

    fn begin(&mut self, tag: u8, area: Bounds) -> Option<()> {
        self.room(1, 21)?;
        let x = i16::try_from(area.x).ok()?;
        let w = u16::try_from(area.w).ok()?;
        let h = u16::try_from(area.h).ok()?;
        self.bytes.push(tag);
        self.bytes.extend_from_slice(&x.to_le_bytes());
        self.bytes.extend_from_slice(&area.y.to_le_bytes());
        self.bytes.extend_from_slice(&w.to_le_bytes());
        self.bytes.extend_from_slice(&h.to_le_bytes());
        Some(())
    }

    pub fn push(&mut self, item: Item<'_>) -> Option<()> {
        match item {
            Item::View { layer, clip } => {
                if let Some(area) = clip {
                    self.begin(6, area)?;
                } else {
                    self.room(1, 2)?;
                    self.bytes.push(7);
                }
                self.bytes.push(layer);
                self.layer = layer;
            }
            Item::Region {
                area,
                node,
                width,
                height,
            } => {
                self.begin(8, area)?;
                self.bytes.extend_from_slice(&node.to_le_bytes());
                self.bytes.extend_from_slice(&width.to_le_bytes());
                self.bytes.extend_from_slice(&height.to_le_bytes());
            }
            Item::Shield { area } => self.begin(9, area)?,
            Item::Anchor { area } => self.begin(11, area)?,
            Item::Outline {
                area,
                color,
                radius,
                width,
            } => {
                self.begin(10, area)?;
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(radius);
                self.bytes.push(width);
            }
            Item::Box {
                area,
                color,
                radius,
            } => {
                self.begin(1, area)?;
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(radius);
            }
            Item::Text {
                area,
                color,
                font,
                label,
            } => {
                self.begin(2, area)?;
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(font);
                self.text(label)?;
            }
            Item::Hit { area, node, url } => {
                self.begin(3, area)?;
                self.bytes.extend_from_slice(&node.to_le_bytes());
                self.text(url)?;
            }
            Item::Raster {
                area,
                width,
                height,
                rgba,
            } => {
                if super::raster_bytes(width, height)? != rgba.len() {
                    return None;
                }
                self.raster_from(area, width, height, rgba, usize::from(width) * 4)?;
                return Some(());
            }
            Item::Field {
                area,
                node,
                start,
                color,
                font,
                label,
            } => {
                self.begin(5, area)?;
                self.bytes.extend_from_slice(&node.to_le_bytes());
                self.bytes.extend_from_slice(&start.to_le_bytes());
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(font);
                self.text(label)?;
            }
        }
        self.count += 1;
        Some(())
    }

    fn begin_raster(&mut self, area: Bounds, width: u16, height: u16) -> Option<usize> {
        let bytes = super::raster_bytes(width, height)?;
        if bytes > self.raster_remaining() {
            return None;
        }
        self.room(1, 15 + bytes)?;
        self.bytes.try_reserve(15 + bytes).ok()?;
        self.begin(4, area)?;
        self.bytes.extend_from_slice(&width.to_le_bytes());
        self.bytes.extend_from_slice(&height.to_le_bytes());
        self.count += 1;
        self.raster += bytes;
        self.scaled.charge(self.layer, area);
        Some(bytes)
    }

    pub fn raster_mut(&mut self, area: Bounds, width: u16, height: u16) -> Option<&mut [u8]> {
        let bytes = self.begin_raster(area, width, height)?;
        let start = self.bytes.len();
        self.bytes.resize(start + bytes, 0);
        Some(&mut self.bytes[start..])
    }

    pub fn raster_from(
        &mut self,
        area: Bounds,
        width: u16,
        height: u16,
        source: &[u8],
        stride: usize,
    ) -> Option<&mut [u8]> {
        let row = usize::from(width) * 4;
        let end = usize::from(height)
            .checked_sub(1)?
            .checked_mul(stride)?
            .checked_add(row)?;
        if stride < row || end > source.len() {
            return None;
        }
        let bytes = self.begin_raster(area, width, height)?;
        let start = self.bytes.len();
        if stride == row {
            self.bytes.extend_from_slice(&source[..bytes]);
        } else {
            for line in source[..end].chunks(stride) {
                self.bytes.extend_from_slice(&line[..row]);
            }
        }
        Some(&mut self.bytes[start..])
    }

    pub fn raster_fits(&self, area: Bounds, bytes: usize) -> bool {
        bytes <= self.raster_remaining() && self.scaled.fits(self.layer, area)
    }

    pub fn raster_remaining(&self) -> usize {
        super::MAX_RASTER_BYTES - self.raster
    }

    pub fn mark(&self) -> Mark {
        Mark {
            offset: self.bytes.len(),
            count: self.count,
            raster: self.raster,
            layer: self.layer,
        }
    }

    pub fn try_segment(&mut self, draw: impl FnOnce(&mut Self) -> Option<()>) -> Option<bool> {
        let start = self.mark();
        self.exhausted = false;
        let result = draw(self);
        if !self.exhausted {
            result?;
            if self.count as usize + 4 <= MAX_COMMANDS
                && self.bytes.len() - self.raster + 64 <= super::MAX_COMMAND_BYTES
            {
                return Some(true);
            }
        }
        let redraw = self.raster != start.raster;
        self.bytes.truncate(start.offset);
        self.raster = start.raster;
        self.layer = start.layer;
        self.count = start.count;
        if redraw {
            self.restore_budget()?;
        }
        self.exhausted = false;
        self.mark_partial();
        Some(false)
    }

    #[cold]
    fn restore_budget(&mut self) -> Option<()> {
        let mut scaled = RasterBudget::new();
        let mut current = DOCUMENT;
        for item in self.frame()?.items() {
            match item {
                Item::View { layer, .. } => current = layer,
                Item::Raster { area, .. } => {
                    scaled.charge(current, area);
                }
                _ => (),
            }
        }
        self.scaled = scaled;
        Some(())
    }

    pub fn limit_height(&mut self, maximum: u32) {
        let height = u32::from_le_bytes(self.bytes[6..10].try_into().unwrap());
        self.bytes[6..10].copy_from_slice(&height.min(maximum.max(1)).to_le_bytes());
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

    pub fn frame(&mut self) -> Option<Frame<'_>> {
        self.bytes[15..17].copy_from_slice(&self.count.to_le_bytes());
        Frame::parse(&self.bytes)
    }

    pub fn checked(&mut self) -> Option<&[u8]> {
        self.frame()?;
        Some(&self.bytes)
    }

    pub fn finish(mut self) -> Option<Vec<u8>> {
        self.checked()?;
        Some(self.bytes)
    }
}
