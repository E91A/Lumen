use super::{Browser, PageSource, Web};
use crate::{
    desktop::view::{Action, View},
    input::{Key, Stroke},
    ui::{Font, Rect, Symbol},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Setting {
    Close,
    Scripts,
    External,
    ReloadOnce,
}

impl Setting {
    fn action(self) -> Web {
        match self {
            Self::Close => Web::Site,
            Self::Scripts => Web::Scripts,
            Self::External => Web::Extras,
            Self::ReloadOnce => Web::ReloadOnce,
        }
    }
}

impl Browser {
    fn site(&self) -> bool {
        self.online()
            && self.native
            && !self.waiting
            && self.location.as_str().starts_with("https://")
    }

    pub(super) fn has_controls(&self) -> bool {
        self.site()
            && self.warning.is_empty()
            && matches!(
                self.interactive.source,
                Some(PageSource::Remote { .. } | PageSource::Passive { .. })
            )
    }

    pub(super) fn toggle_controls(&mut self) {
        if !self.dismiss_controls() && self.site() {
            self.entry = super::Entry::new(self.location);
            self.interactive.send(super::PageInput::Blur);
            self.interactive.controls = Some(Setting::Close);
            self.dragging = None;
        }
    }

    pub(in crate::desktop) fn dismiss_controls(&mut self) -> bool {
        self.interactive.language = None;
        self.interactive.controls.take().is_some()
    }

    pub(super) fn control_key(&mut self, stroke: Stroke, area: Rect) -> Option<Rect> {
        if stroke.ctrl && !stroke.alt && matches!(stroke.key, Key::Char('i' | 'I')) && self.site() {
            self.toggle_controls();
            return Some(area);
        }
        let current = self.interactive.controls?;
        if stroke.ctrl && !stroke.alt && matches!(stroke.key, Key::Char('l' | 'L' | 'a' | 'A')) {
            self.act(Web::Address, area);
        } else if stroke.alt || stroke.ctrl || stroke.key == Key::Super {
            return None;
        } else {
            match stroke.key {
                Key::Escape => {
                    self.dismiss_controls();
                }
                Key::Enter | Key::Char(' ') if stroke.press.repeat => return Some(Rect::default()),
                Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down
                    if self.interactive.language.is_some() =>
                {
                    self.interactive.controls = Some(if current == Setting::Close {
                        Setting::ReloadOnce
                    } else {
                        Setting::Close
                    });
                }
                Key::Enter | Key::Char(' ') => self.act(current.action(), area),
                Key::Tab | Key::Up | Key::Down => {
                    if !self.has_controls() {
                        self.interactive.controls = Some(Setting::Close);
                        return Some(area);
                    }
                    let backward = stroke.key == Key::Up || stroke.key == Key::Tab && stroke.shift;
                    let scripts =
                        matches!(self.interactive.source, Some(PageSource::Remote { .. }));
                    let external = self.interactive.external.is_some();
                    self.interactive.controls = Some(match (current, backward) {
                        (Setting::Close, false) if scripts => Setting::Scripts,
                        (Setting::Close | Setting::Scripts, false) if external => Setting::External,
                        (Setting::Close, true) if external => Setting::External,
                        (Setting::Close | Setting::External, true) if scripts => Setting::Scripts,
                        _ => Setting::Close,
                    });
                }
                _ => return Some(Rect::default()),
            }
        }
        Some(area)
    }

    pub(super) fn connection_label(&self, v: &mut View<'_, '_>, foot: Rect) {
        let t = v.theme;
        if !self.site() {
            v.c.label(
                foot.at(foot.w - 159, 0, 143, foot.h),
                self.status(),
                Font::SmallBold,
                if self.online() { t.good } else { t.muted },
            );
            return;
        }
        let count;
        let label = if self.trackers.total > 0 {
            count = crate::text!(40, "{} blocked", self.trackers.total);
            count.as_str()
        } else {
            "Tracker filter on"
        };
        let x = foot.w - 22 - Font::SmallBold.width(label);
        let hit = foot.at(x - 31, 5, foot.w - x + 17, 28);
        let hot = v.bind(hit, Action::Web(Web::Site));
        if hot {
            v.c.round(hit, 6, t.hover);
        }
        v.c.symbol(Symbol::Shield, foot.at(x - 23, 0, 18, foot.h), 16, t.good);
        v.c.text(
            foot.x + x,
            foot.y + (foot.h - Font::SmallBold.size()) / 2,
            label,
            Font::SmallBold,
            t.good,
        );
    }

    pub(super) fn site_button(&self, v: &mut View<'_, '_>, rect: Rect) {
        let hot = v.bind(rect, Action::Web(Web::Site));
        let t = v.theme;
        let shown = self.interactive.controls.is_some();
        v.c.round(
            rect,
            6,
            if shown {
                t.selection
            } else if hot {
                t.hover
            } else {
                t.control
            },
        );
        let ink = if shown { t.accent } else { t.body };
        v.c.label(
            rect.at(0, 0, rect.w - 20, rect.h),
            "Site controls",
            Font::Bold,
            ink,
        );
        v.c.symbol(
            if shown { Symbol::Down } else { Symbol::Up },
            rect.at(rect.w - 27, 0, 19, rect.h),
            14,
            ink,
        );
    }

    pub(super) fn draw_controls(&self, v: &mut View<'_, '_>, area: Rect) {
        let Some(focus) = self.interactive.controls else {
            return;
        };
        if !self.site() {
            return;
        }
        if let Some(choice) = self.interactive.language {
            self.draw_language(v, area, choice, focus);
            return;
        }
        let permissions = self.has_controls();
        let base = if permissions { 222 } else { 98 };
        let rules = self.trackers.visible(area.h - base - 57);
        let extra = rules.height();
        let height = base + extra;
        let panel = area.at(area.w - 362, area.h - 49 - height, 345, height);
        let t = v.theme;
        v.bind(area, Action::Web(Web::Site));
        v.c.shadow(panel, 10);
        v.c.border(panel, 10, t.line, t.surface);
        v.bind(panel, Action::Focus);
        let x = panel.x + 18;
        let y = panel.y;
        v.c.text(
            x,
            y + 15,
            if permissions {
                "Site controls"
            } else {
                "Privacy"
            },
            Font::Medium,
            t.ink,
        );
        v.tool(
            panel.at(302, 9, 30, 30),
            Action::Web(Web::Site),
            Symbol::Close,
            16,
            focus == Setting::Close,
        );
        v.c.symbol(Symbol::Shield, panel.at(17, 52, 22, 22), 20, t.good);
        v.c.text(
            x + 29,
            y + 45,
            "Tracking protection is on",
            Font::Bold,
            t.ink,
        );
        let detail = match self.trackers.total {
            0 => crate::text!(60, "No requests blocked on this visit"),
            1 => crate::text!(60, "1 request blocked on this visit"),
            n => crate::text!(60, "{} requests blocked on this visit", n),
        };
        v.c.text(x + 29, y + 65, detail.as_str(), Font::Small, t.muted);
        rules.draw(v, panel);
        if !permissions {
            return;
        }
        let y = y + extra;
        v.c.fill(panel.at(17, 94 + extra, 311, 1), t.line);
        let scripts = match self.interactive.source {
            Some(PageSource::Remote { scripts }) => Some(if scripts {
                "Stop scripts"
            } else {
                "Run scripts"
            }),
            _ => None,
        };
        let external = self.interactive.external.map(|allowed| {
            if allowed {
                "Block external"
            } else {
                "Load external"
            }
        });
        for (dy, label, setting, control) in [
            (104, "JavaScript", Setting::Scripts, scripts),
            (144, "External files", Setting::External, external),
        ] {
            v.c.text(x, y + dy + 7, label, Font::Body, t.ink);
            let r = panel.at(193, dy + extra, 134, 31);
            if let Some(action) = control {
                if focus == setting {
                    v.c.round(r.inset(-2), 8, t.accent);
                }
                v.button(r, action, Action::Web(setting.action()), false);
            } else {
                v.c.label(r, "Unavailable", Font::Small, t.muted);
            }
        }
        v.c.text(
            x,
            y + 190,
            "Changes apply until the next page or reload.",
            Font::Small,
            t.muted,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Point;

    const WINDOW: Rect = Rect::new(0, 0, 530, 348);

    fn site(passive: bool, external: bool) -> Browser {
        let mut b = Browser::default();
        b.response("STATUS\t1\tnative\n");
        b.location = super::super::Address::from_str_lossy("https://site.example/");
        b.interactive.remote(passive, true, external);
        b
    }

    fn key(b: &mut Browser, key: Key, ctrl: bool, shift: bool) -> Option<Rect> {
        b.page_key(
            Stroke {
                press: Default::default(),
                key,
                ctrl,
                shift,
                alt: false,
            },
            None,
            WINDOW,
        )
    }

    #[test]
    fn site_controls_never_submit_input_or_change_tracking() {
        let mut b = site(false, true);
        b.trackers.total = 3;
        let rev = b.interactive.revision;
        assert_eq!(key(&mut b, Key::Char('i'), true, false), Some(WINDOW));
        assert_eq!(b.interactive.controls, Some(Setting::Close));
        assert_eq!(
            key(&mut b, Key::Char('x'), false, false),
            Some(Rect::default())
        );
        b.interactive.height = 2000;
        b.wheel(WINDOW, Point::new(74, 180), 200);
        assert_eq!(b.scroll, 0);
        b.click_page(None, WINDOW, Point::new(45, 76));
        assert!(b.interactive.controls.is_none());
        assert_eq!(b.interactive.revision, rev);
        b.act(Web::Site, WINDOW);
        key(&mut b, Key::Tab, false, false);
        assert_eq!(b.interactive.controls, Some(Setting::Scripts));
        key(&mut b, Key::Enter, false, false);
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: false })
        );
        assert_eq!(b.interactive.external, Some(true));
        b.act(Web::Site, WINDOW);
        key(&mut b, Key::Tab, false, true);
        assert_eq!(b.interactive.controls, Some(Setting::External));
        key(&mut b, Key::Char(' '), false, false);
        assert_eq!(b.interactive.external, Some(false));
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: false })
        );
        assert_eq!(b.trackers.total, 3);
        assert!(b.request.is_none());
    }

    #[test]
    fn blocked_navigation_has_a_keyboard_accessible_read_only_report() {
        let mut b = site(false, true);
        b.interactive.reset(None);
        b.warn("Tracking protection blocked this address.");
        b.trackers =
            super::super::protection::Summary::new(1, [("doubleclick.net", 1)].into_iter());
        assert_eq!(key(&mut b, Key::Char('i'), true, false), Some(WINDOW));
        assert_eq!(b.interactive.controls, Some(Setting::Close));
        key(&mut b, Key::Tab, false, false);
        assert_eq!(b.interactive.controls, Some(Setting::Close));
        key(&mut b, Key::Enter, false, false);
        assert_eq!(b.interactive.controls, None);
        assert!(b.request.is_none());
        b.act(Web::Home, WINDOW);
        assert_eq!(b.trackers.total, 0);
        assert_eq!(key(&mut b, Key::Char('i'), true, false), None);
    }

    #[test]
    fn the_menu_only_offers_available_permissions() {
        let mut b = site(true, false);
        b.act(Web::Site, WINDOW);
        key(&mut b, Key::Down, false, false);
        assert_eq!(b.interactive.controls, Some(Setting::Close));
        key(&mut b, Key::Escape, false, false);
        assert!(b.interactive.controls.is_none());
        b.act(Web::Site, WINDOW);
        key(&mut b, Key::Char('l'), true, false);
        assert!(b.interactive.controls.is_none() && b.entry.focused);
        b.act(Web::Home, WINDOW);
        b.act(Web::Site, WINDOW);
        assert!(!b.has_controls() && b.interactive.controls.is_none());
        b.interactive
            .reset(Some(PageSource::File { scripts: false }));
        b.act(Web::Site, WINDOW);
        assert!(b.interactive.controls.is_none());
    }
}
