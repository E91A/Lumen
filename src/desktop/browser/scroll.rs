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
        let size = (length * visible / extent).clamp(20, length - 1);
        let travel = length - size;
        let offset = (travel * position.clamp(0, limit) + limit / 2) / limit;
        let thumb = match axis {
            Axis::X => track.at(offset, 0, size, track.h),
            Axis::Y => track.at(0, offset, track.w, size),
        };
        Some(Self {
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

    pub(super) fn bar_at(&self, area: Rect, p: Point) -> Option<Bar> {
        self.bars(area)
            .into_iter()
            .flatten()
            .find(|b| b.hit().contains(p))
    }

    pub(super) fn paint_bars(&self, v: &mut View<'_, '_>, area: Rect) {
        for bar in self.bars(area).into_iter().flatten() {
            if self.interactive.source.is_none() {
                v.bind(bar.hit(), Action::Web(Web::Page));
                v.c.round(bar.track, 2, v.theme.control);
            } else {
                v.c.glass(bar.track.inset(-1), 3, v.theme.control, 158);
            }
            v.c.glass(bar.thumb, 2, v.theme.muted, 205);
        }
    }

    fn set_position(&mut self, axis: Axis, value: i32) {
        match axis {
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
            self.set_position(axis, bar.value(p, length / 2));
            length / 2
        };
        self.dragging = Some(Drag {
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
        if let Some(bar) = self
            .bars(area)
            .into_iter()
            .flatten()
            .find(|b| b.axis == drag.axis)
        {
            self.set_position(bar.axis, bar.value(p, drag.grip));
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
    use lumen_page_wire::{Bounds, Builder, Item};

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
        let frame = p.finish().unwrap();
        let link = Point::new(view.right() - 80, view.bottom() - 80);
        assert!(b.target(&frame, area, link).is_none());
        for bar in b.bars(area).into_iter().flatten() {
            let grab = bar.thumb.center();
            assert!(b.begin_scroll(area, grab));
            assert!(b.drag_scroll(area, Point::new(2200, 2200), true));
            assert!(b.drag_scroll(area, Point::new(2210, 2200), false));
            assert!(b.dragging.is_none());
        }
        assert_eq!(
            b.target(&frame, area, link),
            Some((21, "https://example.org/"))
        );
        b.key(Key::Left, area);
        assert!(b.target(&frame, area, link).is_none());
        b.key(Key::Right, area);
        assert_eq!(b.target(&frame, area, link).map(|h| h.0), Some(21));
        b.key(Key::Home, area);
        assert_eq!((b.interactive.left, b.scroll), (0, 0));
    }
}
