use super::{
    interactive::{hovered_url, surface},
    regions::{Projection, Space},
    App, Desktop,
};
use crate::ui::{Damage, Rect};
use lumen_page_wire::{Frame, Item};

fn paints((space, item): &(Space, Item<'_>)) -> bool {
    !space.clip.empty()
        && !matches!(
            item,
            Item::Hit { .. } | Item::Anchor { .. } | Item::Shield { .. }
        )
}

fn changes(out: &mut Damage, view: Rect, projection: &Projection, old: Frame<'_>, new: Frame<'_>) {
    if old.width != new.width || old.height != new.height || old.background != new.background {
        out.add(view);
        return;
    }
    let mut before = projection.items(old).filter(paints);
    let mut after = projection.items(new).filter(paints);
    loop {
        let a = before.next();
        let b = after.next();
        if a.is_none() && b.is_none() {
            break;
        }
        if a == b {
            continue;
        }
        for (space, item) in [a, b].into_iter().flatten() {
            let area = match item {
                Item::Text { area, .. }
                | Item::Field { area, .. }
                | Item::Box { area, .. }
                | Item::Outline { area, .. }
                | Item::Raster { area, .. }
                | Item::Photo { area, .. } => area,
                Item::Shadow { area, shadow } => shadow.extent(area),
                _ => continue,
            };
            out.add(space.map(area).intersect(space.clip));
        }

        if out.pixels() >= view.pixels() * 3 / 4 {
            out.add(view);
            break;
        }
    }
}

pub(super) fn reveal(current: i32, view: i32, extent: i32, at: i32, length: i32) -> i32 {
    let inset = (view / 6).clamp(0, 14);
    let next = if at < current + inset && at < view / 4 {
        0
    } else if at < current + inset || length + inset * 2 > view {
        at - inset
    } else if at + length > current + view - inset {
        at + length + inset - view
    } else {
        current
    };
    next.clamp(0, (extent - view).max(0))
}

impl Desktop {
    pub fn web_frame(&mut self, frame: Frame<'_>, previous: Option<Frame<'_>>) {
        let Some(viewport) = self.web_viewport() else {
            return;
        };
        let state = &mut self.reader.interactive;
        let old = previous.filter(|_| state.painted);
        let origin = (state.left, self.reader.scroll);
        let old_key = state.keyboard;
        let mut region_change = state.regions.sync(frame, viewport.width, viewport.height);
        state.painted = true;
        state.width = i32::from(frame.width);
        state.left = state.left.min((state.width - viewport.width).max(0));
        state.height = frame.height as i32;
        self.reader.scroll = self
            .reader
            .scroll
            .min((state.height - viewport.height).max(0));
        if state.receive_focus(frame.focus, frame.editing) {
            region_change |= frame.layered;
            if let Some(r) = state.regions.reveal(frame) {
                state.left = reveal(state.left, viewport.width, state.width, r.x, r.w);
                self.reader.scroll =
                    reveal(self.reader.scroll, viewport.height, state.height, r.y, r.h);
            }
        }
        if let Some((layer, area)) = frame.anchor {
            region_change |= frame.layered;
            if let Some(r) = state.regions.anchor(layer, area) {
                state.left = reveal(state.left, viewport.width, state.width, r.x, r.w);
                self.reader.scroll = reveal(
                    self.reader.scroll,
                    viewport.height,
                    state.height,
                    r.y,
                    viewport.height,
                );
            }
        }
        if !viewport.visible {
            return;
        }
        let area = super::super::chrome::content(self.windows.window(App::Browser).bounds);
        let Some(old) = old else {
            self.damage.add(area);
            return;
        };
        if region_change || origin != (state.left, self.reader.scroll) {
            self.damage.add(area);
            return;
        }
        let mut page = Damage::default();
        let view = surface(area);
        let projection = state.regions.project(view, state.left, self.reader.scroll);
        changes(&mut page, view, &projection, old, frame);
        for &rect in page.rectangles() {
            self.damage.add(rect);
        }
        if old_key != state.keyboard
            || old.focus != frame.focus
            || frame.title != old.title
            || frame.password != old.password
            || frame.partial != old.partial
            || hovered_url(frame, state.hovered) != hovered_url(old, state.hovered)
        {
            self.damage.add(footer(area));
        }
    }
}

pub(in crate::desktop) fn footer(area: Rect) -> Rect {
    area.at(0, area.h - 38, area.w, 38)
}

#[cfg(test)]
mod tests {
    use super::super::regions::Regions;
    use super::*;
    use lumen_page_wire::{Bounds, Builder, Shadow, DOCUMENT, FIRST_REGION, FIXED};
    use std::vec::Vec;

    const VIEW: Rect = Rect::new(50, 80, 800, 480);
    const AREA: Bounds = Bounds {
        x: 24,
        y: 120,
        w: 96,
        h: 24,
    };

    fn scene(layer: u8, color: u32, target: u16) -> Vec<u8> {
        let mut frame = Builder::new(800, 1000, 0xffffffff, false, "").unwrap();
        frame
            .push(Item::Box {
                area: Bounds {
                    x: 0,
                    y: 0,
                    w: 800,
                    h: 1000,
                },
                color: 0xff555555,
                radius: 0,
            })
            .unwrap();
        frame
            .push(Item::Region {
                area: Bounds {
                    x: 40,
                    y: 110,
                    w: 200,
                    h: 24,
                },
                node: 18,
                width: 200,
                height: 190,
            })
            .unwrap();
        frame.push(Item::View { layer, clip: None }).unwrap();
        frame
            .push(Item::Shadow {
                area: AREA,
                shadow: Shadow {
                    radius: 8,
                    color,
                    spread: 0,
                    offset: [0, 2],
                    blur: 4,
                },
            })
            .unwrap();
        frame
            .push(Item::Hit {
                area: AREA,
                node: target,
                url: "",
            })
            .unwrap();
        frame.finish().unwrap()
    }

    fn damaged(left: &[u8], right: &[u8]) -> Damage {
        let mut layers = Regions::default();
        let old = Frame::parse(left).unwrap();
        let new = Frame::parse(right).unwrap();
        layers.sync(old, VIEW.w, VIEW.h);
        assert!(!layers.sync(new, VIEW.w, VIEW.h));
        let projection = layers.project(VIEW, 0, 70);
        let mut damage = Damage::default();
        changes(&mut damage, VIEW, &projection, old, new);
        damage
    }

    #[test]
    fn fixed_overlays_and_scrolled_content_repaint_only_changed_pixels() {
        let fixed = scene(FIXED, 0x30000000, 1);
        let other = scene(FIXED, 0x70000000, 1);
        let document = scene(DOCUMENT, 0x30000000, 1);
        assert_eq!(
            damaged(&fixed, &other).rectangles(),
            &[Rect::new(68, 196, 108, 36)]
        );
        assert_eq!(damaged(&fixed, &document).pixels(), 2 * 108 * 36);
        assert_eq!(damaged(&fixed, &scene(FIXED, 0x30000000, 9)).pixels(), 0);
    }

    #[test]
    fn region_damage_includes_the_visible_part_of_a_shadow() {
        let before = scene(FIRST_REGION, 0x30000000, 1);
        let after = scene(FIRST_REGION, 0x70000000, 1);
        assert_eq!(
            damaged(&before, &after).rectangles(),
            &[Rect::new(90, 126, 86, 18)]
        );
    }
}
