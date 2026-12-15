#![no_std]
#![forbid(unsafe_code)]
#[cfg(any(feature = "encode", test))]
extern crate alloc;
#[cfg(any(feature = "encode", test))]
mod encode;
#[cfg(any(feature = "encode", test))]
pub use encode::{Builder, Mark};

pub const MAX_COMMAND_BYTES: usize = 96 * 1024;

pub const MAX_RASTER_BYTES: usize = 384 * 1024;
const MAX_SCALED_PIXELS: u64 = 2_400_000;
pub const MAX_FRAME: usize = MAX_COMMAND_BYTES + MAX_RASTER_BYTES;
pub const MAX_HEAP: usize = 60 * 1024 * 1024;
pub const MAX_INPUT: usize = 3584 * 1024 + 640;
pub const MAX_COMMANDS: usize = 2048;
pub const MAX_REGIONS: usize = 16;
pub const DOCUMENT: u8 = 0;
pub const FIXED: u8 = 1;
pub const FIRST_REGION: u8 = 2;
pub const FONTS: usize = 17;
pub const MAX_HEIGHT: u32 = 120_000;
pub const MAX_TITLE: usize = 128;
pub const MAX_URL: usize = 480;
const MAGIC: &[u8; 4] = b"PG04";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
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
        width: u16,
        height: u16,
        rgba: &'a [u8],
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
    data: &'a [u8],
    count: u16,
}

#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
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
        (!s.chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')))
        .then_some(s)
    }

    fn item(&mut self) -> Option<Item<'a>> {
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
            2 => {
                let color = self.u32()?;
                let font = self.u8()?;
                if font as usize >= FONTS || area.h > 512 {
                    return None;
                }
                Some(Item::Text {
                    area,
                    color,
                    font,
                    label: self.text(4096)?,
                })
            }
            3 => {
                let node = self.u16()?;
                let url = self.text(MAX_URL)?;
                if node == 0
                    || !url.is_ascii()
                    || !url.is_empty()
                        && (!url.bytes().all(|b| b.is_ascii_graphic())
                            || !(url.starts_with("https://") || url.starts_with("lumen://")))
                {
                    return None;
                }
                Some(Item::Hit { area, node, url })
            }
            4 => {
                let width = self.u16()?;
                let height = self.u16()?;
                let size = raster_bytes(width, height)?;
                Some(Item::Raster {
                    area,
                    width,
                    height,
                    rgba: self.take(size)?,
                })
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
                if label.encode_utf16().count() + usize::from(start) > 4096 {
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

fn scaled_pixels(width: u16, area: Bounds) -> u64 {
    let w = area.w.clamp(0, i32::from(width)) as u64;
    let h = area.h.clamp(0, 1080) as u64;
    w * h
}

fn raster_bytes(width: u16, height: u16) -> Option<usize> {
    if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
        return None;
    }
    let n = usize::from(width) * usize::from(height) * 4;
    (n <= MAX_RASTER_BYTES).then_some(n)
}

impl<'a> Frame<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() > MAX_FRAME {
            return None;
        }
        let mut r = Reader(data);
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
        let data = r.0;
        let mut pixels = 24_000_000u64;
        let mut glyphs = 49_152usize;
        let mut raster = 0usize;
        let mut scaled = MAX_SCALED_PIXELS;
        let mut layered = false;
        let mut current = DOCUMENT;
        let mut anchor = None;
        let mut regions = [0; MAX_REGIONS];
        let mut declared = 0;
        for _ in 0..count {
            match r.item()? {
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
                Item::Outline { area, radius, .. } | Item::Box { area, radius, .. } => {
                    let w = area.w.min(i32::from(width)) as u64;
                    let h = area.h.min(1080) as u64;
                    pixels = pixels.checked_sub(w * h + 4 * u64::from(radius).pow(2))?;
                }
                Item::Text { label, .. } | Item::Field { label, .. } => {
                    glyphs = glyphs.checked_sub(label.len())?
                }
                Item::Hit { .. } => (),
                Item::Raster { area, rgba, .. } => {
                    raster = raster.checked_add(rgba.len())?;
                    if raster > MAX_RASTER_BYTES {
                        return None;
                    }
                    scaled = scaled.checked_sub(scaled_pixels(width, area))?;
                }
            }
        }
        if !r.0.is_empty() || data.len() > MAX_COMMAND_BYTES + raster {
            return None;
        }
        Some(Self {
            width,
            height,
            background,
            layered,
            editing,
            password,
            partial,
            focus,
            anchor,
            title,
            data,
            count,
        })
    }

    pub fn items(self) -> impl Iterator<Item = Item<'a>> {
        let mut decoder = Reader(self.data);
        (0..self.count).map_while(move |_| decoder.item())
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
