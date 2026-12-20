use super::{controls::Setting, App, Browser, Desktop, PageInput, Web};
use crate::{
    desktop::view::{Action, View},
    text,
    ui::{Font, Rect, Symbol},
};

#[derive(Clone, Copy)]
pub(super) struct Choice {
    key: &'static str,
    code: &'static str,
    label: &'static str,
}

impl Desktop {
    pub fn web_offer_language(
        &mut self,
        fields: (&'static str, &'static str, &'static str),
    ) -> bool {
        if self.active() != Some(App::Browser) || !self.reader.offer_language(fields) {
            return false;
        }
        self.invalidate(App::Browser);
        true
    }
}

impl Browser {
    fn language_host(&self) -> Option<&str> {
        if !self.can_reload_page() {
            return None;
        }
        let host = self
            .location
            .as_str()
            .strip_prefix("https://")?
            .split(['/', '?', '#'])
            .next()?;
        (!host.is_empty() && Font::Bold.width(host) <= 302).then_some(host)
    }

    fn offer_language(
        &mut self,
        (key, code, label): (&'static str, &'static str, &'static str),
    ) -> bool {
        if self.language_host().is_none() || self.interactive.controls.is_some() {
            return false;
        }
        self.interactive.send(PageInput::Blur);
        self.interactive.language = Some(Choice { key, code, label });
        self.interactive.controls = Some(Setting::Close);
        self.dragging = None;
        true
    }

    pub(super) fn reload_once(&mut self) {
        let choice = self.interactive.language.take();
        if !self.dismiss_controls() || self.language_host().is_none() {
            return;
        }
        let Some(choice) = choice else {
            return;
        };
        let address = self.location;
        self.navigate(address.as_str(), false);
        if self.waiting
            && self
                .request
                .as_ref()
                .is_some_and(|r| r.as_str().strip_prefix("GET ") == Some(address.as_str()))
        {
            self.request = Some(text!(
                512,
                "ONCE {} {} {}",
                choice.key,
                choice.code,
                address.as_str()
            ));
        }
    }

    pub(super) fn draw_language(
        &self,
        v: &mut View<'_, '_>,
        area: Rect,
        choice: Choice,
        focus: Setting,
    ) {
        let Some(host) = self.language_host() else {
            return;
        };
        let panel = area.at(area.w - 362, area.h - 237, 345, 188);
        let t = v.theme;
        v.bind(area, Action::Web(Web::Site));
        v.c.shadow(panel, 10);
        v.c.border(panel, 10, t.line, t.surface);
        v.bind(panel, Action::Focus);
        let x = panel.x + 18;
        let y = panel.y;
        v.c.symbol(Symbol::Shield, panel.at(17, 15, 23, 23), 20, t.good);
        let title = text!(64, "Reload in {}?", choice.label);
        v.c.text(x + 30, y + 15, title.as_str(), Font::Medium, t.ink);
        v.c.text(x, y + 49, host, Font::Bold, t.ink);
        let detail = if choice.key == "g2g_regional" {
            "Send language, US and USD once."
        } else {
            "Send a language preference once."
        };
        v.c.text(x, y + 73, detail, Font::Body, t.body);
        v.c.text(
            x,
            y + 99,
            "Sign-in and tracking cookies stay blocked.",
            Font::Small,
            t.muted,
        );
        v.c.fill(panel.at(18, 123, 309, 1), t.line);
        for (r, label, setting, action) in [
            (
                panel.at(18, 137, 139, 34),
                "Cancel",
                Setting::Close,
                Web::Site,
            ),
            (
                panel.at(170, 137, 157, 34),
                "Reload once",
                Setting::ReloadOnce,
                Web::ReloadOnce,
            ),
        ] {
            if focus == setting {
                v.c.round(r.inset(-2), 8, t.accent);
            }
            v.button(
                r,
                label,
                Action::Web(action),
                setting == Setting::ReloadOnce,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::PageSource;
    use super::*;
    use crate::input::{Key, Stroke};
    const AREA: Rect = Rect::new(0, 0, 530, 348);
    const CHOICE: (&str, &str, &str) = ("g2g_regional", "fr", "French");

    fn page() -> Browser {
        let mut b = Browser::default();
        b.response("STATUS\t1\tnative\n");
        b.location = super::super::Address::from_str_lossy("https://www.g2g.com/");
        b.interactive.remote(false, true, true);
        b.interactive.painted = true;
        b
    }

    fn press(b: &mut Browser, key: Key, repeat: bool) {
        let mut stroke = Stroke {
            key,
            press: Default::default(),
            ctrl: false,
            alt: false,
            shift: false,
        };
        stroke.press.repeat = repeat;
        b.page_key(stroke, None, AREA);
    }

    #[test]
    fn language_needs_new_input_and_expires_on_cancellation_or_navigation() {
        let mut b = page();
        assert!(b.offer_language(CHOICE));
        assert!(!b.offer_language(("lang", "fr", "French")));
        press(&mut b, Key::Enter, false);
        assert!(b.interactive.language.is_none());
        assert!(b.request.is_none());
        assert!(b.offer_language(CHOICE));
        press(&mut b, Key::Tab, false);
        press(&mut b, Key::Enter, true);
        assert!(b.request.is_none());
        press(&mut b, Key::Escape, false);
        b.act(Web::ReloadOnce, AREA);
        assert!(b.request.is_none());
        assert!(b.offer_language(CHOICE));
        b.act(Web::Home, AREA);
        b.act(Web::ReloadOnce, AREA);
        assert!(b.interactive.language.is_none());
        assert!(b.request.is_none());
    }

    #[test]
    fn approval_is_scoped_to_the_current_native_page_and_not_its_history() {
        let mut b = page();
        let count = b.count;
        assert!(b.offer_language(CHOICE));
        press(&mut b, Key::Tab, false);
        press(&mut b, Key::Enter, false);
        assert_eq!(
            b.request.take().unwrap().as_str(),
            "ONCE g2g_regional fr https://www.g2g.com/"
        );
        assert!(b.interactive.language.is_none());
        assert_eq!(b.count, count);
        b.act(Web::Refresh, AREA);
        assert_eq!(
            b.request.take().unwrap().as_str(),
            "GET https://www.g2g.com/"
        );
    }

    #[test]
    fn inactive_pages_cannot_prompt_for_language() {
        let mut b = page();
        b.native = false;
        assert!(!b.offer_language(CHOICE));
        b.native = true;
        b.interactive.painted = false;
        assert!(!b.offer_language(CHOICE));
        b.interactive.painted = true;
        b.interactive.source = Some(PageSource::Remote { scripts: false });
        assert!(!b.offer_language(CHOICE));
        b.interactive.source = Some(PageSource::File { scripts: true });
        assert!(!b.offer_language(CHOICE));
        b.interactive.source = Some(PageSource::Remote { scripts: true });
        b.act(Web::Address, AREA);
        assert!(!b.offer_language(CHOICE));
    }
}
