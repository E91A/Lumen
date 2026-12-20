use super::{interactive, Browser, Document, Web};
use crate::{
    desktop::view::{Action, View},
    ui::{Font, Rect, Symbol},
};
use lumen_page_wire::{Frame, Item};

pub(super) const FACES: [Font; lumen_page_wire::FONTS] = [
    Font::Tiny,
    Font::Small,
    Font::SmallBold,
    Font::Body,
    Font::Bold,
    Font::Text,
    Font::Strong,
    Font::Medium,
    Font::Heading,
    Font::Title,
    Font::Large,
    Font::Display,
    Font::Hero,
    Font::Mono,
    Font::Code,
    Font::Reading,
    Font::Lead,
    Font::Subheading,
    Font::Headline,
    Font::Banner,
    Font::Showcase,
];

pub(super) fn content(area: Rect) -> Rect {
    let width = (area.w - 80).min(694);
    area.at((area.w - width) / 2, 78, width, area.h - 124)
}

pub(super) fn address(area: Rect) -> Rect {
    area.at(155, 10, area.w - 302, 34)
}

fn visible_address(entry: &super::Entry, address: Rect) -> (&str, usize) {
    let text = entry.text.as_str();
    if !entry.focused || entry.selected {
        return (text, entry.cursor);
    }
    let f = Font::Body;
    let width = (address.w - 79).max(0);
    let start = f.suffix(&text[..entry.cursor], width);
    let slice = &text[start..];
    let end = f.fit(slice, width);
    (&slice[..end], entry.cursor - start)
}

pub(super) fn edit_damage(area: Rect, old: &super::Entry, new: &super::Entry) -> Rect {
    let address = address(area);
    let font = Font::Body;
    let (a, before) = visible_address(old, address);
    let (b, after) = visible_address(new, address);
    let y = address.y + (address.h - font.size()) / 2 - 2;
    font.edit_bounds(a, b, Some(before), Some(after))
        .move_by(address.x + 34, y)
}

impl Browser {
    fn toolbar(&self, v: &mut View<'_, '_>, area: Rect) {
        let t = v.theme;
        let row = area.at(0, 0, area.w, 54);
        for (i, (icon, action, allowed)) in [
            (Symbol::Back, Web::Back, self.position > 0),
            (Symbol::Next, Web::Next, self.position + 1 < self.count),
            if self.loading() {
                (Symbol::Close, Web::Stop, true)
            } else {
                (Symbol::Reload, Web::Refresh, true)
            },
            (Symbol::Browser, Web::Home, true),
        ]
        .into_iter()
        .enumerate()
        {
            let button = row.at(10 + i as i32 * 34, 10, 33, 33);
            if allowed && (!self.waiting || self.loading()) {
                v.tool(button, Action::Web(action), icon, 18, false);
            } else {
                v.c.symbol(icon, button, 18, t.line);
            }
        }
        let address = address(area);
        let hot = v.bind(address, Action::Web(Web::Address));
        let outline = if self.entry.focused {
            t.accent
        } else if hot {
            t.muted
        } else {
            t.line
        };
        v.c.border(address, 6, outline, t.control);
        let valid = !self.entry.focused
            && self.location.as_str().starts_with("https://")
            && !self.waiting
            && self.warning.is_empty()
            && (!self.page.is_empty() || self.interactive.painted);
        let icon = if valid { Symbol::Lock } else { Symbol::Search };
        v.c.symbol(icon, address.at(5, 0, 28, address.h), 16, t.muted);
        let f = Font::Body;
        let (visible, cursor) = visible_address(&self.entry, address);
        let field = address.at(34, 0, address.w - 72, address.h);
        if self.entry.focused && self.entry.selected {
            v.c.round(
                field.at(-2, 6, (f.width(visible) + 4).min(field.w + 4), 22),
                3,
                t.selection,
            );
        }
        if visible.is_empty() || (!self.entry.focused && visible == super::HOME) {
            v.c.truncate(field, "Search DuckDuckGo or enter an address", f, t.muted);
        } else {
            v.c.truncate(field, visible, f, t.ink);
        }
        if self.entry.focused && !self.entry.selected {
            v.c.fill(field.at(f.width(&visible[..cursor]), 9, 1, 16), t.accent);
        }
        v.tool(
            address.at(address.w - 31, 3, 28, 28),
            Action::Web(Web::Visit),
            Symbol::Next,
            16,
            false,
        );
        let access = row.at(row.w - 135, 10, 118, 34);
        if self.access != super::Access::Unavailable {
            let paused = self.access == super::Access::Offline;
            let label = if paused { "Go online" } else { "Work offline" };
            v.button(access, label, Action::Web(Web::Toggle), paused);
        } else {
            v.c.label(access, "Offline", Font::Bold, t.muted);
        }
        v.c.fill(row.at(0, row.h - 1, row.w, 1), t.line);
    }

    fn paint_frame(&self, v: &mut View<'_, '_>, area: Rect, frame: Frame<'_>) {
        let viewport = interactive::surface(area);
        let height = frame.height as i32;
        let scroll = self.scroll.min((height - viewport.h).max(0));
        let left = self
            .interactive
            .left
            .min((i32::from(frame.width) - viewport.w).max(0));
        let projection = self.interactive.regions.project(viewport, left, scroll);

        v.bind(viewport, Action::Web(Web::Page));
        v.c.clipped(viewport, |c| {
            c.fill(viewport, frame.background & 0xffffff);
            for (space, item) in projection.items(frame) {
                if space.clip.empty() {
                    continue;
                }
                c.clipped(space.clip, |c| match item {
                    Item::Shadow { area, shadow } => c.box_shadow(space.map(area), shadow),
                    Item::Outline {
                        area,
                        color,
                        radius,
                        width,
                    } => {
                        c.outline(
                            space.map(area),
                            i32::from(radius),
                            i32::from(width),
                            color & 0xffffff,
                            (color >> 24) as u8,
                        );
                    }
                    Item::Box {
                        area,
                        color,
                        radius,
                    } => {
                        let alpha = (color >> 24) as u8;
                        if alpha != 0 {
                            c.glass(space.map(area), radius as i32, color & 0xffffff, alpha);
                        }
                    }
                    Item::Raster {
                        area,
                        radius,
                        width,
                        height,
                        rgba,
                    } => {
                        c.rgba(space.map(area), width, height, rgba, radius);
                    }
                    Item::Photo {
                        area,
                        radius,
                        image,
                    } => c.photo(space.map(area), image, radius),
                    Item::Text {
                        area,
                        color,
                        font,
                        label,
                        ..
                    }
                    | Item::Field {
                        area,
                        color,
                        font,
                        label,
                        ..
                    } if color >> 24 != 0 => {
                        let r = space.map(area);
                        let f = FACES[font as usize];
                        let baseline = if f.size() <= 18 {
                            1
                        } else {
                            (f.size() + 4) / 8
                        };
                        let spacing = match item {
                            Item::Text { spacing, .. } => spacing,
                            _ => 0,
                        };
                        c.clipped(r, |c| {
                            c.spaced_text(
                                r.x,
                                r.y + (r.h - f.size()) / 2 - baseline,
                                label,
                                f,
                                color & 0xffffff,
                                spacing,
                            )
                        });
                    }
                    _ => (),
                });
            }
        });
        self.paint_bars(v, area);
    }

    pub fn draw(&self, v: &mut View<'_, '_>, area: Rect, frame: Option<Frame<'_>>) {
        self.toolbar(v, area);
        let t = v.theme;
        let bounds = content(area);
        let foot = super::footer(area);
        v.c.fill(foot.at(0, 0, foot.w, 1), t.line);
        let mut target = None;
        if self.waiting {
            let label = if self.loading() {
                "Loading…    Esc to stop"
            } else {
                "Connecting…"
            };
            v.c.label(bounds, label, Font::Medium, t.body);
        } else if self.warning.as_str() == "Tracking protection blocked this address."
            && self.native
            && self.online()
        {
            self.denied(v, bounds);
        } else if !self.warning.is_empty() {
            let reason = self.warning.as_str();
            let title = if reason == "Loading stopped." {
                "Page stopped"
            } else if reason.starts_with("HTTP 403 · Browser verification") {
                "This site requires browser verification"
            } else if self.access == super::Access::Offline {
                "Web access is off"
            } else {
                "Couldn’t open this page"
            };
            v.c.truncate(bounds.at(0, 0, bounds.w, 46), title, Font::Heading, t.ink);
            let mut y = 54;
            for line in
                super::super::editor::lines::Lines::new(reason, bounds.w, Font::Text).take(4)
            {
                v.c.text(bounds.x, bounds.y + y, line.text, Font::Text, t.body);
                y += 24;
            }
            y += 20;
            v.button(
                bounds.at(0, y, 126, 34),
                "Start page",
                Action::Web(Web::Home),
                false,
            );
            if self.online()
                && self.location.as_str().starts_with("https://")
                && !self.entry.focused
            {
                v.button(
                    bounds.at(136, y, 110, 34),
                    "Try again",
                    Action::Web(Web::Refresh),
                    false,
                );
            }
        } else if self.interactive.source.is_some() {
            let view = interactive::surface(area);
            if self.interactive.painted && !v.c.visible(view) && !v.c.visible(foot) {
                v.bind(view, Action::Web(Web::Page));
            } else if let Some(frame) = frame.filter(|_| self.interactive.painted) {
                self.paint_frame(v, area, frame);
                target = interactive::hovered_url(frame, self.interactive.hovered)
                    .or_else(|| interactive::hovered_url(frame, self.interactive.keyboard))
                    .or_else(|| frame.password.then_some("Password entry is disabled"))
                    .or_else(|| {
                        self.interactive
                            .scripts_stopped
                            .then_some("Scripts stopped · Static view")
                    })
                    .or_else(|| frame.partial.then_some("Showing part of this page"))
                    .or_else(|| (!frame.title.is_empty()).then_some(frame.title));
            } else {
                v.c.label(bounds, "Opening page…", Font::Medium, t.body);
            }
        } else {
            let doc = Document(self.page.as_str());
            target = self.selected_link.and_then(|id| doc.link(id));
            let tall = doc.height(bounds.w);
            let scroll = self.scroll.min((tall - bounds.h).max(0));
            doc.layout(bounds.w, |line| {
                let r = bounds.at(
                    line.left,
                    line.top - scroll,
                    bounds.w - line.left,
                    line.height,
                );
                if r.bottom() <= bounds.y || r.y >= bounds.bottom() {
                    return;
                }
                let color = if let Some(index) = line.target {
                    let link = r
                        .at(0, 0, line.font.width(line.text), line.height)
                        .intersect(bounds);
                    if self.selected_link == Some(index) {
                        let highlight = link.at(-4, 0, link.w + 8, link.h).intersect(bounds);
                        v.c.round(highlight, 3, t.selection);
                    }
                    if v.bind(link, Action::Web(Web::Link(index))) {
                        target = doc.link(index);
                        if r.bottom() <= bounds.bottom() {
                            v.c.fill(link.at(0, link.h - 2, link.w, 1), t.accent);
                        }
                    }
                    t.accent
                } else if line.font == Font::Text {
                    t.body
                } else if line.font == Font::Small {
                    t.muted
                } else {
                    t.ink
                };
                v.c.clipped(bounds, |canvas| {
                    canvas.text(r.x, r.y, line.text, line.font, color)
                });
            });
            if tall > bounds.h {
                self.paint_bars(v, area);
                v.tool(
                    area.at(area.w - 30, 60, 26, 26),
                    Action::Web(Web::Scroll(-180)),
                    Symbol::Up,
                    16,
                    false,
                );
                v.tool(
                    area.at(area.w - 30, area.h - 71, 26, 26),
                    Action::Web(Web::Scroll(180)),
                    Symbol::Down,
                    16,
                    false,
                );
            }
        }
        let status = target.filter(|_| !self.interactive.form_blocked).unwrap_or(
            if self.interactive.form_blocked {
                "Search here is unavailable. Try Ctrl + L."
            } else if !self.warning.is_empty() {
                if self.trackers.total > 0 {
                    "View the shield for details"
                } else {
                    "Page unavailable"
                }
            } else if self.location.as_str().starts_with("lumen://") {
                "On this computer"
            } else if self.interactive.painted {
                "HTTPS"
            } else if self.reading == super::Reading::Fallback {
                "Page stopped  ·  Text view"
            } else {
                "Text and links"
            },
        );
        let mut available = foot.w - 184;
        if let Some(super::PageSource::File { scripts }) = self.interactive.source {
            let action = if scripts {
                "Stop scripts"
            } else {
                "Run scripts"
            };
            v.button(
                foot.at(foot.w - 280, 5, 121, 28),
                action,
                Action::Web(Web::Scripts),
                false,
            );
            available -= 123;
        }
        if self.has_controls() {
            self.site_button(v, foot.at(available - 110, 5, 131, 28));
            available -= 140;
        }
        if self.has_preview() && self.warning.is_empty() {
            v.button(
                foot.at(available - 76, 5, 94, 28),
                "Text view",
                Action::Web(Web::Text),
                false,
            );
            available -= 102;
        } else if self.reading != super::Reading::Original && self.warning.is_empty() {
            v.button(
                foot.at(available - 102, 5, 120, 28),
                "Reload page",
                Action::Web(Web::Refresh),
                false,
            );
            available -= 128;
        }
        v.c.truncate(
            foot.at(18, 0, available.max(0), foot.h),
            status,
            Font::Small,
            t.muted,
        );
        self.connection_label(v, foot);
        self.draw_controls(v, area);
    }
}
