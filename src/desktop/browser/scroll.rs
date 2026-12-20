use super::{draw, interactive, Browser, Document, Web};
use crate::{
    desktop::view::{Action, View},
    ui::{Point, Rect},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    fn coord(self, p: Point) -> i32 {
        if self == Self::X {
            p.x
        } else {
            p.y
        }
    }

    fn start(self, r: Rect) -> i32 {
        if self == Self::X {
            r.x
        } else {
            r.y
        }
    }

    fn len(self, r: Rect) -> i32 {
        if self == Self::X {
            r.w
        } else {
            r.h
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bar {
    region: u16,
    axis: Axis,
    track: Rect,
    thumb: Rect,
    limit: i32,
}

impl Bar {
    fn new(axis: Axis, track: Rect, visible: i32, extent: i32, position: i32) -> Option<Self> {
        let limit = extent - visible;
        let length = axis.len(track);
        if limit <= 0 || length <= 24 || visible <= 0 {
            return None;
        }
        let size = ((i64::from(length) * i64::from(visible) / i64::from(extent)) as i32)
            .clamp(20, length - 1);
        let travel = length - size;
        let offset = (travel * position.clamp(0, limit) + limit / 2) / limit;
        let thumb = match axis {
            Axis::X => track.at(offset, 0, size, track.h),
            Axis::Y => track.at(0, offset, track.w, size),
        };
        Some(Self {
            region: 0,
            axis,
            track,
            thumb,
            limit,
        })
    }

    fn hit(self) -> Rect {
        match self.axis {
            Axis::X => self.track.at(0, -5, self.track.w, self.track.h + 10),
            Axis::Y => self.track.at(-5, 0, self.track.w + 10, self.track.h),
        }
    }

    fn value(self, p: Point, grip: i32) -> i32 {
        let travel = self.axis.len(self.track) - self.axis.len(self.thumb);
        let offset = (self.axis.coord(p) - self.axis.start(self.track) - grip).clamp(0, travel);
        (offset * self.limit + travel / 2) / travel
    }
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    region: u16,
    axis: Axis,
    grip: i32,
    revision: u64,
}

impl Browser {
    fn bars(&self, area: Rect) -> [Option<Bar>; 2] {
        if self.waiting || !self.warning.is_empty() {
            return [None, None];
        }
        let state = &self.interactive;
        if state.regions.covered() {
            return [None, None];
        }
        if state.source.is_none() {
            let view = draw::content(area);
            let height = Document(self.page.as_str()).height(view.w);
            let track = area.at(area.w - 12, 96, 5, area.h - 178);
            return [None, Bar::new(Axis::Y, track, view.h, height, self.scroll)];
        }
        let v = interactive::surface(area);
        let h_track = v.at(6, v.h - 9, v.w - 20, 4);
        let v_track = v.at(v.w - 9, 6, 4, v.h - 20);
        [
            Bar::new(Axis::X, h_track, v.w, state.width, state.left),
            Bar::new(Axis::Y, v_track, v.h, state.height, self.scroll),
        ]
    }

    fn region_bars(&self, area: Rect) -> impl Iterator<Item = Bar> + '_ {
        let v = interactive::surface(area);
        let state = &self.interactive;
        let projection = state.regions.project(v, state.left, self.scroll);
        state
            .regions
            .iter()
            .enumerate()
            .skip(state.regions.first_visible())
            .flat_map(move |(i, region)| {
                let rect = projection.window(i);
                let mut bars = [None, None];
                if rect.w >= 26 && rect.h >= 26 && !self.waiting && self.warning.is_empty() {
                    let x = rect.at(4, rect.h - 7, rect.w - 14, 4);
                    let y = rect.at(rect.w - 7, 4, 4, rect.h - 14);
                    bars[0] = Bar::new(
                        Axis::X,
                        x,
                        region.area.w,
                        region.area.w + region.limit.x,
                        region.offset.x,
                    );
                    bars[1] = Bar::new(
                        Axis::Y,
                        y,
                        region.area.h,
                        region.area.h + region.limit.y,
                        region.offset.y,
                    );
                }
                bars.into_iter().flatten().map(|mut bar| {
                    bar.region = region.id;
                    bar
                })
            })
    }

    pub(in crate::desktop) fn wheel(&mut self, area: Rect, p: Point, delta: i32) {
        if self.interactive.controls.is_some() {
            return;
        }
        let view = interactive::surface(area);
        let state = &mut self.interactive;
        if state.source.is_some() && self.warning.is_empty() && state.regions.iter().len() != 0 {
            let projection = state.regions.project(view, state.left, self.scroll);
            if state.regions.wheel(&projection, p, delta) {
                return;
            }
        }
        self.act(Web::Scroll(delta), area);
    }

    pub(super) fn bar_at(&self, area: Rect, p: Point) -> Option<Bar> {
        self.region_bars(area)
            .filter(|b| b.hit().contains(p))
            .last()
            .or_else(|| {
                self.bars(area)
                    .into_iter()
                    .flatten()
                    .find(|b| b.hit().contains(p))
            })
    }

    pub(super) fn paint_bars(&self, v: &mut View<'_, '_>, area: Rect) {
        for bar in self
            .bars(area)
            .into_iter()
            .flatten()
            .chain(self.region_bars(area))
        {
            if self.interactive.source.is_none() {
                v.bind(bar.hit(), Action::Web(Web::Page));
                v.c.round(bar.track, 2, v.theme.control);
            } else if bar.region == 0 {
                v.c.glass(bar.track.inset(-1), 3, v.theme.control, 158);
            } else {
                v.c.glass(bar.track.inset(-1), 3, 0x89919b, 32);
                v.c.glass(bar.thumb, 2, 0x78818c, 178);
                continue;
            }
            v.c.glass(bar.thumb, 2, v.theme.muted, 205);
        }
    }

    fn set_position(&mut self, bar: Bar, value: i32) {
        if let Some(region) = self.interactive.regions.get_mut(bar.region) {
            match bar.axis {
                Axis::X => region.offset.x = value,
                Axis::Y => region.offset.y = value,
            }
            return;
        }
        match bar.axis {
            Axis::X => self.interactive.left = value,
            Axis::Y => self.scroll = value,
        }
    }

    pub(super) fn begin_scroll(&mut self, area: Rect, p: Point) -> bool {
        let Some(bar) = self.bar_at(area, p) else {
            return false;
        };
        let axis = bar.axis;
        let offset = axis.coord(p) - axis.start(bar.thumb);
        let length = axis.len(bar.thumb);
        let grip = if (0..length).contains(&offset) {
            offset
        } else {
            self.set_position(bar, bar.value(p, length / 2));
            length / 2
        };
        self.dragging = Some(Drag {
            region: bar.region,
            axis,
            grip,
            revision: self.interactive.revision,
        });
        true
    }

    pub(in crate::desktop) fn drag_scroll(&mut self, area: Rect, p: Point, held: bool) -> bool {
        let Some(drag) = self.dragging.take() else {
            return false;
        };
        if drag.revision != self.interactive.revision {
            return false;
        }
        let selected = self
            .bars(area)
            .into_iter()
            .flatten()
            .chain(self.region_bars(area))
            .find(|b| b.axis == drag.axis && b.region == drag.region);
        if let Some(bar) = selected {
            self.set_position(bar, bar.value(p, drag.grip));
            if held {
                self.dragging = Some(drag);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Key;
    use lumen_page_wire::{Bounds, Builder, Frame, Item};

    #[test]
    fn in_page_anchors_align_nested_content_without_becoming_links() {
        use lumen_page_wire::FIRST_REGION;
        let mut b = Browser::default();
        let mut list = Builder::new(480, 1600, 0xffffffff, false, "Guide").unwrap();
        let window = Bounds {
            x: 20,
            y: 720,
            w: 400,
            h: 180,
        };
        let heading = Bounds {
            x: 30,
            y: 1090,
            w: 100,
            h: 28,
        };
        list.push(Item::Region {
            area: window,
            node: 8,
            width: 400,
            height: 880,
        })
        .unwrap();
        list.push(Item::View {
            layer: FIRST_REGION,
            clip: None,
        })
        .unwrap();
        list.push(Item::Anchor { area: heading }).unwrap();
        let data = list.finish().unwrap();
        let frame = Frame::parse(&data).unwrap();
        let regions = &mut b.interactive.regions;
        regions.sync(frame, 480, 400);
        let (layer, r) = frame.anchor.unwrap();
        let mapped = regions.anchor(layer, r).unwrap();
        assert_eq!(regions.get_mut(8).unwrap().offset.y, 356);
        assert_eq!(mapped.y, 734);
        assert_eq!(
            super::super::damage::reveal(0, 400, 1600, mapped.y, 400),
            720
        );
    }

    #[test]
    fn track_captures_pointer_and_links_follow_both_offsets() {
        let mut b = Browser::default();
        let area = Rect::new(80, 40, 640, 520);
        let view = interactive::surface(area);
        b.interactive.painted = true;
        b.interactive.width = 1200;
        b.interactive.height = 920;
        let mut p = Builder::new(1200, 920, 0xffffff, false, "Example").unwrap();
        p.push(Item::Hit {
            area: Bounds {
                x: 1100,
                y: 820,
                w: 60,
                h: 40,
            },
            node: 21,
            url: "https://example.org/",
        })
        .unwrap();
        let bytes = p.finish().unwrap();
        let frame = Frame::parse(&bytes).unwrap();
        let link = Point::new(view.right() - 80, view.bottom() - 80);
        assert!(b.target(Some(frame), area, link).is_none());
        for bar in b.bars(area).into_iter().flatten() {
            let grab = bar.thumb.center();
            assert!(b.begin_scroll(area, grab));
            assert!(b.drag_scroll(area, Point::new(2200, 2200), true));
            assert!(b.drag_scroll(area, Point::new(2210, 2200), false));
            assert!(b.dragging.is_none());
        }
        assert_eq!(
            b.target(Some(frame), area, link),
            Some((21, "https://example.org/"))
        );
        b.key(Key::Left, area);
        assert!(b.target(Some(frame), area, link).is_none());
        b.key(Key::Right, area);
        assert_eq!(b.target(Some(frame), area, link).map(|h| h.0), Some(21));
        b.key(Key::Home, area);
        assert_eq!((b.interactive.left, b.scroll), (0, 0));
    }

    #[test]
    fn clipped_modal_owns_pointer_drag_wheel_and_keyboard_focus() {
        use lumen_page_wire::{FIRST_REGION, FIXED};
        let area = Rect::new(52, 36, 560, 400);
        let v = interactive::surface(area);
        let mut b = Browser::default();
        b.interactive.painted = true;
        b.interactive.width = 560;
        b.interactive.height = 920;
        b.scroll = 86;
        let mut list = Builder::new(560, 920, 0, false, "").unwrap();
        let base = Bounds {
            x: 0,
            y: 0,
            w: 560,
            h: 920,
        };
        let dialog = Bounds {
            x: 20,
            y: 60,
            w: 320,
            h: 180,
        };
        list.push(Item::Hit {
            area: base,
            node: 1,
            url: "https://example.org/",
        })
        .unwrap();
        list.push(Item::View {
            layer: FIXED,
            clip: None,
        })
        .unwrap();
        list.push(Item::Shield { area: base }).unwrap();
        list.push(Item::Region {
            area: dialog,
            node: 19,
            width: 320,
            height: 580,
        })
        .unwrap();
        list.push(Item::View {
            layer: FIRST_REGION,
            clip: Some(Bounds {
                x: 40,
                y: 70,
                w: 240,
                h: 570,
            }),
        })
        .unwrap();
        list.push(Item::Hit {
            area: Bounds {
                x: 30,
                y: 480,
                w: 210,
                h: 70,
            },
            node: 31,
            url: "https://example.org/next",
        })
        .unwrap();
        list.set_focus(31);
        let bytes = list.finish().unwrap();
        let frame = Frame::parse(&bytes).unwrap();
        assert!(b.interactive.regions.sync(frame, v.w, v.h));
        let p = Point::new(v.x + 64, v.y + 108);
        assert!(b.target(Some(frame), area, p).is_none());
        b.wheel(area, p, 400);
        assert_eq!(b.scroll, 86);
        assert_eq!(
            b.target(Some(frame), area, p),
            Some((31, "https://example.org/next"))
        );
        assert!(b
            .target(Some(frame), area, Point::new(v.x + 36, p.y))
            .is_none());
        assert!(!b.interactive.regions.sync(frame, v.w, v.h));
        let grip = b.region_bars(area).next().unwrap().thumb.center();
        assert!(b.begin_scroll(area, grip));
        assert!(b.drag_scroll(area, Point::new(grip.x, 20), false));
        assert!(b.target(Some(frame), area, p).is_none());
        assert!(b.interactive.regions.reveal(frame).is_none());
        let projection = b.interactive.regions.project(v, 0, b.scroll);
        let (r, _) = projection.focus(frame).unwrap();
        assert_eq!(r.h, 70);
        assert_eq!(projection.target(frame, r.center()).unwrap().0, 31);
        b.interactive.reset(None);
        assert_eq!(b.interactive.regions.iter().len(), 0);
    }
}
