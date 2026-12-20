#![no_std]
#![forbid(unsafe_code)]
#[cfg(any(feature = "encode", test))]
extern crate alloc;
#[cfg(any(feature = "encode", test))]
mod encode;
#[cfg(any(feature = "encode", test))]
pub use encode::{Builder, Mark, RasterId};

mod budget;
pub mod photo;
mod retained;
pub use photo::Photo;
pub use retained::RetainedFrame;

pub const MAX_COMMAND_BYTES: usize = 96 * 1024;

pub const MAX_IMAGE_FILE: usize = 384 * 1024;
pub const MAX_RASTER_BYTES: usize = 384 * 1024;
pub const MAX_FRAME: usize = MAX_COMMAND_BYTES + MAX_RASTER_BYTES;
pub const MAX_HEAP: usize = 60 * 1024 * 1024;
pub const MAX_INPUT: usize = 3584 * 1024 + 640;
pub const MAX_COMMANDS: usize = 2048;
pub const MAX_REGIONS: usize = 16;
pub const DOCUMENT: u8 = 0;
pub const FIXED: u8 = 1;
pub const FIRST_REGION: u8 = 2;
pub const FONTS: usize = 21;
pub const MAX_HEIGHT: u32 = 120_000;
pub const MAX_TITLE: usize = 128;
pub const MAX_URL: usize = 480;
const MAGIC: &[u8; 4] = b"PG05";
const RASTER_SLOTS: usize = 32;
const ROUNDED: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy)]
pub struct ImageArea {
    pub bounds: Bounds,
    pub radius: u8,
}

impl From<Bounds> for ImageArea {
    fn from(bounds: Bounds) -> Self {
        Self { bounds, radius: 0 }
    }
}

impl Bounds {
    pub fn rounded(self, radius: u8) -> ImageArea {
        ImageArea {
            bounds: self,
            radius,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shadow {
    pub color: u32,
    pub radius: u8,
    pub offset: [i8; 2],
    pub blur: u8,
    pub spread: i8,
}

impl Shadow {
    fn valid(self) -> bool {
        self.radius <= 64 && self.blur <= 48 && self.spread.unsigned_abs() <= 32
    }

    pub fn padding(self) -> i32 {
        (i32::from(self.blur) * 3 + 1) / 2 + i32::from(self.spread)
    }

    pub fn extent(self, area: Bounds) -> Bounds {
        let pad = self.padding();
        Bounds {
            x: area.x + i32::from(self.offset[0]) - pad,
            y: area.y + i32::from(self.offset[1]) - pad,
            w: (area.w + pad * 2).max(0),
            h: (area.h + pad * 2).max(0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item<'a> {
    View {
        layer: u8,
        clip: Option<Bounds>,
    },
    Region {
        area: Bounds,
        node: u16,
        width: u16,
        height: u32,
    },
    Shield {
        area: Bounds,
    },
    Anchor {
        area: Bounds,
    },
    Shadow {
        area: Bounds,
        shadow: Shadow,
    },
    Outline {
        area: Bounds,
        color: u32,
        radius: u8,
        width: u8,
    },
    Box {
        area: Bounds,
        color: u32,
        radius: u8,
    },
    Text {
        area: Bounds,
        color: u32,
        font: u8,
        spacing: i8,
        label: &'a str,
    },

    Field {
        area: Bounds,
        node: u16,
        start: u16,
        color: u32,
        font: u8,
        label: &'a str,
    },
    Hit {
        area: Bounds,
        node: u16,
        url: &'a str,
    },
    Raster {
        area: Bounds,
        radius: u8,
        width: u16,
        height: u16,
        rgba: &'a [u8],
    },
    Photo {
        area: Bounds,
        radius: u8,
        image: Photo<'a>,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub width: u16,
    pub height: u32,
    pub background: u32,
    pub layered: bool,
    pub editing: bool,
    pub password: bool,
    pub partial: bool,
    pub focus: u16,
    pub anchor: Option<(u8, Bounds)>,
    pub title: &'a str,
    packet: &'a [u8],
    start: u16,
    count: u16,
}

#[derive(Clone, Copy)]
struct Reader<'a, const VALIDATE: bool>(&'a [u8]);

#[derive(Default)]
struct Rasters<'a> {
    slots: [Option<(u8, &'a [u8])>; RASTER_SLOTS],
    count: usize,
    bytes: usize,
}

impl<'a, const VALIDATE: bool> Reader<'a, VALIDATE> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(part)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn text(&mut self, max: usize) -> Option<&'a str> {
        let len = self.u16()? as usize;
        if len > max {
            return None;
        }
        let s = core::str::from_utf8(self.take(len)?).ok()?;
        (!VALIDATE
            || !s.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            }))
        .then_some(s)
    }

    fn raster(&mut self, area: Bounds, kind: u8, radius: u8) -> Option<Item<'a>> {
        let width = self.u16()?;
        let height = self.u16()?;
        if kind == 14 {
            let size = [width, height];
            let crop = [self.u16()?, self.u16()?, self.u16()?, self.u16()?];
            let invert = self.u8()?;
            let blocks = self.take(photo::encoded_size(size)?)?;
            let image = Photo::new(size, crop, invert, blocks)?;
            return Some(Item::Photo {
                area,
                radius,
                image,
            });
        }
        let size = raster_bytes(width, height)?;
        Some(Item::Raster {
            area,
            radius,
            width,
            height,
            rgba: self.take(size)?,
        })
    }

    fn item(&mut self, rasters: &mut Rasters<'a>) -> Option<Item<'a>> {
        let kind = self.u8()?;
        if kind == 7 {
            return Some(Item::View {
                layer: self.u8()?,
                clip: None,
            });
        }
        let area = Bounds {
            x: i32::from(self.u16()? as i16),
            y: self.u32()? as i32,
            w: i32::from(self.u16()?),
            h: i32::from(self.u16()?),
        };
        if !(-8192..=8192).contains(&area.x)
            || !(-8192..=MAX_HEIGHT as i32).contains(&area.y)
            || !(1..=8192).contains(&area.w)
            || area.h <= 0
        {
            return None;
        }
        let (kind, radius) = if kind & ROUNDED != 0 {
            let code = kind & !ROUNDED;
            let radius = self.u8()?;
            if !matches!(code, 4 | 12 | 14) || !(1..=64).contains(&radius) {
                return None;
            }
            (code, radius)
        } else {
            (kind, 0)
        };
        match kind {
            1 => {
                let color = self.u32()?;
                let radius = self.u8()?;
                (radius <= 64).then_some(Item::Box {
                    area,
                    color,
                    radius,
                })
            }
            15 => {
                let shadow = Shadow {
                    color: self.u32()?,
                    radius: self.u8()?,
                    offset: [self.u8()? as i8, self.u8()? as i8],
                    blur: self.u8()?,
                    spread: self.u8()? as i8,
                };
                shadow.valid().then_some(Item::Shadow { area, shadow })
            }
            2 | 13 => {
                let color = self.u32()?;
                let font = self.u8()?;
                let spacing = if kind == 13 { self.u8()? as i8 } else { 0 };
                if font as usize >= FONTS || area.h > 512 || !(-16..=64).contains(&spacing) {
                    return None;
                }
                Some(Item::Text {
                    area,
                    color,
                    font,
                    spacing,
                    label: self.text(4096)?,
                })
            }
            3 => {
                let node = self.u16()?;
                let url = self.text(MAX_URL)?;
                if VALIDATE
                    && (node == 0
                        || !url.is_empty()
                            && (!url.bytes().all(|b| b.is_ascii_graphic())
                                || !(url.starts_with("https://") || url.starts_with("lumen://"))))
                {
                    return None;
                }
                Some(Item::Hit { area, node, url })
            }
            4 | 14 => {
                let source = self.0;
                let image = self.raster(area, kind, radius)?;
                let encoded = source.len() - self.0.len();
                let header = if kind == 14 { 13 } else { 4 };
                rasters.bytes = rasters.bytes.checked_add(encoded - header)?;
                if rasters.bytes > MAX_RASTER_BYTES {
                    return None;
                }
                if let Some(slot) = rasters.slots.get_mut(rasters.count) {
                    *slot = Some((kind, &source[..encoded]));
                    rasters.count += 1;
                }
                Some(image)
            }
            12 => {
                let index = usize::from(self.u8()?);
                let (kind, data) = rasters.slots.get(index).copied().flatten()?;
                Reader::<VALIDATE>(data).raster(area, kind, radius)
            }
            5 => {
                let node = self.u16()?;
                let start = self.u16()?;
                let color = self.u32()?;
                let font = self.u8()?;
                if node == 0 || start > 4096 || font as usize >= FONTS || area.h > 512 {
                    return None;
                }
                let label = self.text(4096)?;
                if VALIDATE && label.encode_utf16().count() + usize::from(start) > 4096 {
                    return None;
                }
                Some(Item::Field {
                    area,
                    node,
                    start,
                    color,
                    font,
                    label,
                })
            }
            6 => Some(Item::View {
                layer: self.u8()?,
                clip: Some(area),
            }),
            8 => {
                let node = self.u16()?;
                let width = self.u16()?;
                let height = self.u32()?;
                if node == 0
                    || !(area.w..=8192).contains(&i32::from(width))
                    || !(area.h as u32..=MAX_HEIGHT).contains(&height)
                    || (i32::from(width) == area.w && height as i32 == area.h)
                {
                    return None;
                }
                Some(Item::Region {
                    area,
                    node,
                    width,
                    height,
                })
            }
            9 => Some(Item::Shield { area }),
            11 => Some(Item::Anchor { area }),
            10 => {
                let color = self.u32()?;
                let radius = self.u8()?;
                let width = self.u8()?;
                (radius <= 64 && (1..=32).contains(&width)).then_some(Item::Outline {
                    area,
                    color,
                    radius,
                    width,
                })
            }
            _ => None,
        }
    }
}

fn raster_bytes(width: u16, height: u16) -> Option<usize> {
    if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
        return None;
    }
    let n = usize::from(width) * usize::from(height) * 4;
    (n <= MAX_RASTER_BYTES).then_some(n)
}

impl<'a> Frame<'a> {
    fn header(data: &'a [u8]) -> Option<Self> {
        if data.len() > MAX_FRAME {
            return None;
        }
        let mut r = Reader::<true>(data);
        if r.take(4)? != MAGIC {
            return None;
        }
        let width = r.u16()?;
        let height = r.u32()?;
        let background = r.u32()?;
        let flags = r.u8()?;
        if flags & !7 != 0 {
            return None;
        }
        let editing = flags & 1 != 0;
        let password = flags & 2 != 0;
        let partial = flags & 4 != 0;
        let count = r.u16()?;
        let focus = r.u16()?;
        if !(64..=4096).contains(&width)
            || !(1..=MAX_HEIGHT).contains(&height)
            || count as usize > MAX_COMMANDS
        {
            return None;
        }
        let title = r.text(MAX_TITLE)?;
        Some(Self {
            width,
            height,
            background,
            layered: false,
            editing,
            password,
            partial,
            focus,
            anchor: None,
            title,
            packet: data,
            start: (data.len() - r.0.len()).try_into().ok()?,
            count,
        })
    }

    fn commands(self) -> &'a [u8] {
        &self.packet[usize::from(self.start)..]
    }

    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let mut frame = Self::header(data)?;
        let data = frame.commands();
        let mut r = Reader::<true>(data);
        let mut cost = budget::PaintCost::default();
        let mut rasters = Rasters::default();
        let mut scaled = budget::RasterBudget::new();
        let mut layered = false;
        let mut current = DOCUMENT;
        let mut anchor = None;
        let mut regions = [0; MAX_REGIONS];
        let mut declared = 0;
        for _ in 0..frame.count {
            let item = r.item(&mut rasters)?;
            cost.add(frame.width, &item);
            if !cost.fits() {
                return None;
            }
            match item {
                Item::View { layer, .. } => {
                    if layer >= FIRST_REGION + declared as u8 {
                        return None;
                    }
                    current = layer;
                    layered = true;
                }
                Item::Anchor { area } => {
                    if anchor.replace((current, area)).is_some() {
                        return None;
                    }
                }
                Item::Region { node, .. } => {
                    if declared == MAX_REGIONS || regions[..declared].contains(&node) {
                        return None;
                    }
                    regions[declared] = node;
                    declared += 1;
                    layered = true;
                }
                Item::Shield { .. } => layered = true,
                Item::Shadow { .. }
                | Item::Outline { .. }
                | Item::Box { .. }
                | Item::Text { .. }
                | Item::Field { .. }
                | Item::Hit { .. } => (),
                Item::Raster { area, .. } | Item::Photo { area, .. } => {
                    if !scaled.charge(current, area) {
                        return None;
                    }
                }
            }
        }
        if !r.0.is_empty() || data.len() > MAX_COMMAND_BYTES + rasters.bytes {
            return None;
        }
        frame.layered = layered;
        frame.anchor = anchor;
        Some(frame)
    }

    pub fn items(self) -> impl Iterator<Item = Item<'a>> {
        let mut decoder = Reader::<false>(self.commands());
        let mut rasters = Rasters::default();
        (0..self.count).map_while(move |_| decoder.item(&mut rasters))
    }

    pub fn focused(self) -> Option<(Bounds, &'a str)> {
        if self.focus == 0 {
            return None;
        }
        self.items().find_map(|op| match op {
            Item::Hit { area, node, url } if node == self.focus => Some((area, url)),
            _ => None,
        })
    }

    pub fn target(self, x: i32, y: i32) -> Option<(u16, &'a str)> {
        let mut hit = None;
        let mut visible = true;
        let mut layers = [true; MAX_REGIONS + 2];
        let mut next = 2;
        let contains = |r: Bounds| x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h;
        for item in self.items() {
            match item {
                Item::View { layer, clip } => {
                    visible = layers[layer as usize] && clip.is_none_or(contains)
                }
                Item::Region { area, .. } => {
                    layers[next] = visible && contains(area);
                    next += 1;
                }
                Item::Shield { area } if visible && contains(area) => hit = None,
                Item::Hit { area, node, url } if visible && contains(area) => {
                    hit = Some((node, url))
                }
                _ => (),
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests;
