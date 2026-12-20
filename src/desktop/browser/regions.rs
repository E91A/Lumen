use crate::{
    fixed::Text,
    ui::{Point, Rect},
};
use core::fmt::Write;
use lumen_page_wire::{Bounds, Frame, Item, DOCUMENT, FIRST_REGION, FIXED, MAX_REGIONS};

const BASE: usize = FIRST_REGION as usize;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Region {
    pub id: u16,
    pub area: Rect,
    pub offset: Point,
    pub limit: Point,
    parent: u8,
    clip: Option<Bounds>,
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct Regions {
    entries: [Region; MAX_REGIONS],
    count: usize,
    cover: Option<usize>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Space {
    pub clip: Rect,
    origin: Point,
}

impl Space {
    pub fn map(&self, area: Bounds) -> Rect {
        Rect::new(
            self.origin.x + area.x,
            self.origin.y + area.y,
            area.w,
            area.h,
        )
    }

    fn clipped(mut self, clip: Option<Bounds>) -> Self {
        if let Some(area) = clip {
            self.clip = self.clip.intersect(self.map(area));
        }
        self
    }
}

pub(super) struct Projection {
    layers: [Space; MAX_REGIONS + BASE],
}

impl Projection {
    pub fn items<'a, 'b>(&'b self, frame: Frame<'a>) -> impl Iterator<Item = (Space, Item<'a>)> + 'b
    where
        'a: 'b,
    {
        let mut current = self.layers[DOCUMENT as usize];
        frame.items().filter_map(move |item| match item {
            Item::Region { .. } => None,
            Item::View { layer, clip } => {
                current = self.layers[usize::from(layer)].clipped(clip);
                None
            }
            _ => Some((current, item)),
        })
    }

    pub fn target<'a>(&self, frame: Frame<'a>, point: Point) -> Option<(u16, &'a str)> {
        let mut result = None;
        for (space, item) in self.items(frame) {
            if !space.clip.contains(point) {
                continue;
            }
            match item {
                Item::Shield { area } if space.map(area).contains(point) => result = None,
                Item::Hit { area, node, url } if space.map(area).contains(point) => {
                    result = Some((node, url))
                }
                _ => (),
            }
        }
        result
    }

    pub fn focus<'a>(&self, frame: Frame<'a>) -> Option<(Rect, &'a str)> {
        self.items(frame).find_map(|(space, item)| match item {
            Item::Hit { area, node, url } if node == frame.focus => {
                Some((space.map(area).intersect(space.clip), url))
            }
            _ => None,
        })
    }

    pub fn window(&self, index: usize) -> Rect {
        self.layers[BASE + index].clip
    }
}

impl Regions {
    pub fn sync(&mut self, frame: Frame<'_>, width: i32, height: i32) -> bool {
        if !frame.layered {
            let changed = self.count != 0 || self.cover.is_some();
            self.count = 0;
            self.cover = None;
            return changed;
        }
        let mut next = Self::default();
        let mut parent = DOCUMENT;
        let mut clip = None;
        for item in frame.items() {
            match item {
                Item::View { layer, clip: mask } => {
                    parent = layer;
                    clip = mask;
                }
                Item::Shield { area }
                    if parent == FIXED
                        && clip.is_none()
                        && area.x <= 0
                        && area.y <= 0
                        && area.x + area.w >= width
                        && area.y + area.h >= height =>
                {
                    next.cover = Some(next.count)
                }
                Item::Region {
                    area,
                    node,
                    width,
                    height,
                } => {
                    let limit = Point::new(i32::from(width) - area.w, height as i32 - area.h);
                    let old = self
                        .iter()
                        .find(|r| r.id == node)
                        .map(|r| r.offset)
                        .unwrap_or_default();
                    next.entries[next.count] = Region {
                        id: node,
                        area: Rect::new(area.x, area.y, area.w, area.h),
                        parent,
                        clip,
                        limit,
                        offset: Point::new(old.x.min(limit.x), old.y.min(limit.y)),
                    };
                    next.count += 1;
                }
                _ => (),
            }
        }
        let dirty = *self != next;
        *self = next;
        dirty
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Region> + ExactSizeIterator {
        self.entries[..self.count].iter()
    }

    pub fn covered(&self) -> bool {
        self.cover.is_some()
    }

    pub fn first_visible(&self) -> usize {
        self.cover.unwrap_or(0)
    }

    pub fn get_mut(&mut self, id: u16) -> Option<&mut Region> {
        self.entries[..self.count].iter_mut().find(|r| r.id == id)
    }

    pub fn project(&self, view: Rect, left: i32, top: i32) -> Projection {
        let mut layers = [Space::default(); MAX_REGIONS + BASE];
        layers[DOCUMENT as usize] = Space {
            origin: Point::new(view.x - left, view.y - top),
            clip: view,
        };
        layers[FIXED as usize] = Space {
            origin: Point::new(view.x, view.y),
            clip: view,
        };
        for (i, r) in self.iter().enumerate() {
            let space = layers[r.parent as usize].clipped(r.clip);
            let visible = r
                .area
                .move_by(space.origin.x, space.origin.y)
                .intersect(space.clip);
            layers[BASE + i] = Space {
                clip: visible,
                origin: Point::new(space.origin.x - r.offset.x, space.origin.y - r.offset.y),
            };
        }
        Projection { layers }
    }

    pub fn wheel(&mut self, projection: &Projection, point: Point, delta: i32) -> bool {
        let first = self.first_visible();
        for (i, r) in self.entries[..self.count]
            .iter_mut()
            .enumerate()
            .skip(first)
            .rev()
        {
            if !projection.window(i).contains(point) {
                continue;
            }
            let next = r.offset.y.saturating_add(delta).clamp(0, r.limit.y);
            if next != r.offset.y {
                r.offset.y = next;
                return true;
            }
        }
        self.covered()
    }

    pub fn scroll_keys(&mut self, key: crate::input::Key, projection: &Projection) -> bool {
        use crate::input::Key;
        if !self.covered() {
            return false;
        }
        let first = self.first_visible();
        let Some((i, r)) = self.entries[..self.count]
            .iter_mut()
            .enumerate()
            .skip(first)
            .filter(|(_, r)| r.limit.y > 0)
            .max_by_key(|(i, _)| projection.window(*i).pixels())
        else {
            return false;
        };
        let step = (projection.window(i).h - 26).max(28);
        let delta = match key {
            Key::PageDown | Key::Char(' ') => step,
            Key::PageUp => -step,
            Key::Up => -62,
            Key::Down => 62,
            Key::End => i32::MAX,
            Key::Home => i32::MIN,
            _ => return false,
        };
        r.offset.y = r.offset.y.saturating_add(delta).clamp(0, r.limit.y);
        true
    }

    pub fn reveal(&mut self, frame: Frame<'_>) -> Option<Rect> {
        let mut layer = DOCUMENT;
        for item in frame.items() {
            match item {
                Item::View { layer: id, .. } => layer = id,
                Item::Hit { area, node, .. } if node == frame.focus => {
                    return self.expose(layer, area, false);
                }
                _ => (),
            }
        }
        None
    }

    pub fn anchor(&mut self, layer: u8, area: Bounds) -> Option<Rect> {
        if self
            .cover
            .is_some_and(|first| (layer as usize) < BASE + first)
        {
            return None;
        }
        self.expose(layer, area, true)
    }

    fn expose(&mut self, mut layer: u8, area: Bounds, align_top: bool) -> Option<Rect> {
        let mut r = Rect::new(area.x, area.y, area.w, area.h);
        while layer >= FIRST_REGION {
            let window = self.entries[..self.count].get_mut((layer - FIRST_REGION) as usize)?;
            let a = window.area;
            window.offset.x =
                super::damage::reveal(window.offset.x, a.w, a.w + window.limit.x, r.x - a.x, r.w);
            window.offset.y = super::damage::reveal(
                window.offset.y,
                a.h,
                a.h + window.limit.y,
                r.y - a.y,
                if align_top { a.h } else { r.h },
            );
            r = r.move_by(-window.offset.x, -window.offset.y).intersect(a);
            layer = window.parent;
        }
        (layer == DOCUMENT).then_some(r)
    }
}

pub(super) fn scroll_request(message: &str) -> Option<(u16, Point)> {
    let mut args = message.split(' ');
    let id = args.next()?.parse::<u16>().ok()?;
    let x = args.next()?.parse::<u16>().ok()?;
    let y = args.next()?.parse::<u32>().ok()?;
    if args.next().is_some() || x > 8192 || y > lumen_page_wire::MAX_HEIGHT {
        return None;
    }
    Some((id, Point::new(i32::from(x), y as i32)))
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct ScrollOffsets {
    root: Point,
    layers: [(u16, Point); MAX_REGIONS],
}

impl ScrollOffsets {
    pub fn update(&mut self, root: Point, regions: &Regions) -> Option<Text<384>> {
        let mut next = Self {
            root,
            ..Self::default()
        };
        for (slot, region) in next
            .layers
            .iter_mut()
            .zip(regions.iter().filter(|r| r.offset != Point::default()))
        {
            *slot = (region.id, region.offset);
        }
        if *self == next {
            return None;
        }
        let mut message = Text::new();
        write!(message, "SCROLL\t{}\t{}", root.x, root.y).ok()?;
        for (id, offset) in next.layers.iter().take_while(|(id, _)| *id != 0) {
            write!(message, "\t{}\t{}\t{}", id, offset.x, offset.y).ok()?;
        }
        *self = next;
        Some(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_only_changed_scroll_positions_and_released_layers() {
        let mut regions = Regions::default();
        let mut previous = ScrollOffsets::default();
        assert!(previous.update(Point::default(), &regions).is_none());
        let root = Point::new(0, 320);
        assert_eq!(
            previous.update(root, &regions).unwrap().as_str(),
            "SCROLL\t0\t320"
        );
        regions.count = 1;
        regions.entries[0].id = 4;
        assert!(previous.update(root, &regions).is_none());
        regions.entries[0].offset = Point::new(15, 1024);
        assert_eq!(
            previous.update(root, &regions).unwrap().as_str(),
            "SCROLL\t0\t320\t4\t15\t1024"
        );
        assert!(previous.update(root, &regions).is_none());
        assert_eq!(
            previous.update(root, &Regions::default()).unwrap().as_str(),
            "SCROLL\t0\t320"
        );
    }

    #[test]
    fn script_requests_accept_only_complete_bounded_coordinates() {
        assert_eq!(
            scroll_request("1 8192 120000"),
            Some((1, Point::new(8192, 120000)))
        );
        for text in [
            "1 8193 0",
            "1 0 120001",
            "1 0",
            "1 0 1 0",
            "1 -1 0",
            "65536 0 0",
        ] {
            assert!(scroll_request(text).is_none());
        }
    }

    #[test]
    fn largest_scroll_snapshot_fits_one_message() {
        let mut regions = Regions {
            count: MAX_REGIONS,
            ..Regions::default()
        };
        for (index, r) in regions.entries.iter_mut().enumerate() {
            r.id = u16::MAX - index as u16;
            r.offset = Point::new(8192, 120000);
        }
        let message = ScrollOffsets::default()
            .update(Point::new(4096, 120000), &regions)
            .unwrap();
        assert_eq!(message.as_str().split('\t').count(), 3 + 3 * MAX_REGIONS);
    }
}
