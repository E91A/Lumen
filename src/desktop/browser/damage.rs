use super::{
    interactive::{hovered_url, surface},
    App, Desktop,
};
use crate::ui::{Damage, Rect};
use lumen_page_wire::{Frame, Item};

fn pixels(item: Item<'_>) -> bool {
    !matches!(item, Item::Hit { .. })
}

fn changes(out: &mut Damage, view: Rect, left: i32, scroll: i32, old: Frame<'_>, new: Frame<'_>) {
    if old.width != new.width || old.height != new.height || old.background != new.background {
        out.add(view);
        return;
    }
    if old.layered || new.layered {
        if !old.items().eq(new.items()) {
            out.add(view);
        }
        return;
    }
    let mut before = old.items().filter(|i| pixels(*i));
    let mut after = new.items().filter(|i| pixels(*i));
    loop {
        let a = before.next();
        let b = after.next();
        if a.is_none() && b.is_none() {
            break;
        }
        if a == b {
            continue;
        }
        for item in [a, b].into_iter().flatten() {
            if let Item::Text { area, .. }
            | Item::Field { area, .. }
            | Item::Box { area, .. }
            | Item::Outline { area, .. }
            | Item::Raster { area, .. } = item
            {
                out.add(
                    view.at(area.x - left, area.y - scroll, area.w, area.h)
                        .intersect(view),
                );
            }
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
        state.editing = frame.editing;
        self.reader.scroll = self
            .reader
            .scroll
            .min((state.height - viewport.height).max(0));
        let keyboard = core::mem::take(&mut state.tab_pending);
        if state.focus != frame.focus {
            state.focus = frame.focus;
            state.keyboard = 0;
            if keyboard {
                state.keyboard = frame.focus;
                region_change |= frame.layered;
                if let Some(r) = state.regions.reveal(frame) {
                    state.left = reveal(state.left, viewport.width, state.width, r.x, r.w);
                    self.reader.scroll =
                        reveal(self.reader.scroll, viewport.height, state.height, r.y, r.h);
                }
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
            state.tab_pending = false;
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
        changes(
            &mut page,
            surface(area),
            state.left,
            self.reader.scroll,
            old,
            frame,
        );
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
