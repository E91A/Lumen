use super::{
    budget::{PaintCost, RasterBudget},
    Bounds, Frame, ImageArea, Item, DOCUMENT, MAGIC, MAX_COMMANDS, MAX_FRAME, MAX_TITLE,
};
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct RasterId(u8);

#[derive(Clone, Copy)]
pub struct Mark {
    cost: PaintCost,
    offset: usize,
    count: u16,
    raster: usize,
    inline: u16,
    draws: u16,
    layer: u8,
}

pub struct Builder {
    cost: PaintCost,
    width: u16,
    bytes: Vec<u8>,
    count: u16,
    raster: usize,
    inline: u16,
    draws: u16,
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
            cost: PaintCost::default(),
            width,
            bytes,
            count: 0,
            raster: 0,
            inline: 0,
            draws: 0,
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

    fn image_command(&mut self, tag: u8, site: ImageArea, bytes: usize) -> Option<()> {
        if site.radius > 64 {
            return None;
        }
        let rounded = site.radius != 0;
        let size = bytes + usize::from(rounded);
        self.room(1, size)?;
        self.bytes.try_reserve(size).ok()?;
        self.begin(
            if rounded { tag | super::ROUNDED } else { tag },
            site.bounds,
        )?;
        if rounded {
            self.bytes.push(site.radius);
        }
        Some(())
    }

    pub fn push(&mut self, item: Item<'_>) -> Option<()> {
        self.cost.add(self.width, &item);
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
            Item::Shadow { area, shadow } => {
                if !shadow.valid() {
                    return None;
                }
                self.begin(15, area)?;
                self.bytes.extend_from_slice(&shadow.color.to_le_bytes());
                self.bytes.extend_from_slice(&[
                    shadow.radius,
                    shadow.offset[0] as u8,
                    shadow.offset[1] as u8,
                    shadow.blur,
                    shadow.spread as u8,
                ]);
            }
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
                spacing,
                label,
            } => {
                self.begin(if spacing == 0 { 2 } else { 13 }, area)?;
                self.bytes.extend_from_slice(&color.to_le_bytes());
                self.bytes.push(font);
                if spacing != 0 {
                    self.bytes.push(spacing as u8);
                }
                self.text(label)?;
            }
            Item::Hit { area, node, url } => {
                self.begin(3, area)?;
                self.bytes.extend_from_slice(&node.to_le_bytes());
                self.text(url)?;
            }
            Item::Raster {
                area,
                radius,
                width,
                height,
                rgba,
            } => {
                if super::raster_bytes(width, height)? != rgba.len() {
                    return None;
                }
                self.raster_from(
                    area.rounded(radius),
                    width,
                    height,
                    rgba,
                    usize::from(width) * 4,
                )?;
                return Some(());
            }
            Item::Photo {
                area,
                radius,
                image,
            } => {
                let bytes = image.blocks.len();
                if !self.raster_fits(area, bytes) {
                    self.exhausted = true;
                    return None;
                }
                self.image_command(14, area.rounded(radius), 24 + bytes)?;
                for n in image.size.into_iter().chain(image.crop) {
                    self.bytes.extend_from_slice(&n.to_le_bytes());
                }
                self.bytes.push(image.invert);
                self.bytes.extend_from_slice(image.blocks);
                self.raster += bytes;
                self.inline += 1;
                self.draws += 1;
                self.scaled.charge(self.layer, area);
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

    fn begin_raster(&mut self, site: ImageArea, width: u16, height: u16) -> Option<usize> {
        let area = site.bounds;
        let bytes = super::raster_bytes(width, height)?;
        if bytes > self.raster_remaining() {
            return None;
        }
        self.image_command(4, site, 15 + bytes)?;
        self.bytes.extend_from_slice(&width.to_le_bytes());
        self.bytes.extend_from_slice(&height.to_le_bytes());
        self.count += 1;
        self.raster += bytes;
        self.inline += 1;
        self.draws += 1;
        self.scaled.charge(self.layer, area);
        Some(bytes)
    }

    pub fn raster_mut(
        &mut self,
        area: impl Into<ImageArea>,
        width: u16,
        height: u16,
    ) -> Option<&mut [u8]> {
        let bytes = self.begin_raster(area.into(), width, height)?;
        let start = self.bytes.len();
        self.bytes.resize(start + bytes, 0);
        Some(&mut self.bytes[start..])
    }

    pub fn raster_from(
        &mut self,
        area: impl Into<ImageArea>,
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
        let bytes = self.begin_raster(area.into(), width, height)?;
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

    pub fn last_raster(&self) -> Option<RasterId> {
        let index = usize::from(self.inline.checked_sub(1)?);
        (index < super::RASTER_SLOTS).then_some(RasterId(index as u8))
    }

    pub fn repeat_raster(&mut self, site: impl Into<ImageArea>, id: RasterId) -> Option<bool> {
        let site = site.into();
        let area = site.bounds;
        if u16::from(id.0) >= self.inline {
            return None;
        }
        if !self.scaled.fits(self.layer, area) {
            self.mark_partial();
            return Some(false);
        }
        self.image_command(12, site, 12)?;
        self.bytes.push(id.0);
        self.count += 1;
        self.draws += 1;
        self.scaled.charge(self.layer, area);
        Some(true)
    }

    pub fn raster_fits(&self, area: Bounds, bytes: usize) -> bool {
        bytes <= self.raster_remaining() && self.scaled.fits(self.layer, area)
    }

    pub fn raster_remaining(&self) -> usize {
        super::MAX_RASTER_BYTES - self.raster
    }

    pub fn mark(&self) -> Mark {
        Mark {
            cost: self.cost,
            offset: self.bytes.len(),
            count: self.count,
            raster: self.raster,
            inline: self.inline,
            draws: self.draws,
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
                && self.cost.fits()
            {
                return Some(true);
            }
        }
        let redraw = self.draws != start.draws;
        self.cost = start.cost;
        self.bytes.truncate(start.offset);
        self.raster = start.raster;
        self.inline = start.inline;
        self.draws = start.draws;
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
                Item::Raster { area, .. } | Item::Photo { area, .. } => {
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
            || begin.draws != end.draws
            || end.raster > self.raster
        {
            return None;
        }
        let mut part = Self::new(self.width, 1, 0, false, "")?;
        let header = part.bytes.len();
        draw(&mut part)?;
        if part.raster != 0 || part.draws != 0 {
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
        let cost = self.cost.replace(begin.cost, end.cost, part.cost)?;
        end.cost = end.cost.replace(begin.cost, end.cost, part.cost)?;
        self.cost = cost;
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
