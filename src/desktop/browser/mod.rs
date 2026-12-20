mod address;
use address::Entry;
mod connection;
mod controls;
use connection::Access;
mod damage;
pub(super) use damage::footer;
mod draw;
mod forms;
mod interactive;
mod language;
use interactive::Interactive;
pub use interactive::{PageInput, PageSource, Viewport};
mod page;
mod protection;
mod regions;
mod scroll;

use super::{App, Desktop};
use crate::{fixed::Text, input::Key, text, transport::MAX_PAGE};
use page::{Document, HOME};

type Address = Text<480>;

pub(super) fn address_area(area: crate::ui::Rect) -> crate::ui::Rect {
    draw::address(area).inset(-2)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Web {
    Back,
    Next,
    Home,
    Page,
    Site,
    ReloadOnce,
    Scripts,
    Extras,
    Refresh,
    Stop,
    Text,
    Address,
    Visit,
    Toggle,
    CheckLink,
    Link(usize),
    Scroll(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Original,
    Text,
    Fallback,
}

pub struct Browser {
    interactive: Interactive,
    location: Address,
    entry: Entry,
    access: Access,
    trackers: protection::Summary,
    native: bool,
    link: Text<40>,
    waiting: bool,
    request: Option<Text<512>>,
    page: Text<MAX_PAGE>,
    reading: Reading,
    selected_link: Option<usize>,
    history: [Address; 10],
    position: usize,
    count: usize,
    scroll: i32,
    dragging: Option<scroll::Drag>,
    warning: Text<180>,
}

impl Default for Browser {
    fn default() -> Self {
        let home = Address::from_str_lossy(HOME);
        Self {
            interactive: Interactive::default(),
            location: home,
            entry: Entry::new(home),
            access: Access::Unavailable,
            trackers: protection::Summary::default(),
            native: false,
            link: Text::from_str_lossy("Offline"),
            waiting: false,
            request: None,
            page: Text::from_str_lossy(page::START),
            reading: Reading::Original,
            selected_link: None,
            history: [home; 10],
            position: 0,
            count: 1,
            scroll: 0,
            dragging: None,
            warning: Text::new(),
        }
    }
}

impl Browser {
    fn set_history(&mut self, location: Address) {
        if self.history[self.position] == location {
            return;
        }
        if self.position + 1 == self.history.len() {
            self.history.rotate_left(1);
        } else {
            self.position += 1;
        }
        self.history[self.position] = location;
        self.count = self.position + 1;
    }

    fn submit(&mut self) {
        if self.waiting {
            return;
        }
        match address::resolve(self.entry.text.as_str()) {
            Ok(destination) => self.navigate(destination.as_str(), true),
            Err(reason) => self.warn(reason),
        }
    }

    fn navigate(&mut self, url: &str, record: bool) {
        if self.waiting {
            return;
        }
        self.selected_link = None;
        if url.len() > 480 {
            self.warn("This address is too long.");
            return;
        }
        let address = Address::from_str_lossy(url);
        if url == "lumen://file" {
            if !matches!(self.interactive.source, Some(PageSource::File { .. })) {
                self.warn("Reopen the original web page in Files.");
                return;
            }
            self.interactive
                .reset(Some(PageSource::File { scripts: false }));
        } else if url == HOME || url == "lumen://convert" {
            self.interactive.reset(Some(if url == HOME {
                PageSource::Home
            } else {
                PageSource::Converter
            }));
            self.page.clear();
        } else if let Some(contents) = page::local(url, self.native) {
            self.interactive.reset(None);
            self.page = Text::from_str_lossy(contents);
        } else {
            if !url.starts_with("https://")
                || !url.is_ascii()
                || url.bytes().any(|b| !(33..=126).contains(&b))
            {
                self.warn("Use an HTTPS address without spaces.");
                return;
            }
            if !self.begin_visit(url) {
                return;
            }
            self.interactive.reset(None);
            self.page.clear();
        }
        self.trackers = protection::Summary::default();
        self.reading = Reading::Original;
        self.location = address;
        self.entry = Entry::new(address);
        self.warning.clear();
        self.scroll = 0;
        if record {
            self.set_history(address);
        }
    }

    fn warn(&mut self, s: &str) {
        self.dismiss_controls();
        if self.access == Access::Connecting {
            self.access = Access::Ready;
        }
        self.warning = Text::from_str_lossy(s);
        self.waiting = false;
    }

    fn response(&mut self, packet: &str) {
        self.selected_link = None;
        self.waiting = false;
        let (header, body) = packet.split_once('\n').unwrap_or((packet, ""));
        let (kind, message) = header.split_once('\t').unwrap_or(("", ""));
        match kind {
            "STATUS" => self.link_status(message),
            "PAGE"
                if self.online()
                    && message.starts_with("https://")
                    && message.len() <= 480
                    && message.is_ascii()
                    && !body.is_empty()
                    && body.len() <= MAX_PAGE =>
            {
                self.interactive.reset(None);
                self.location = Address::from_str_lossy(message);
                self.entry = Entry::new(self.location);
                self.history[self.position] = self.location;
                self.page = Text::from_str_lossy(body);
                self.reading = Reading::Original;
                self.scroll = 0;
                self.warning.clear();
            }
            "ERROR" => self.warn(message),
            _ => self.warn("The reader rejected an invalid page."),
        }
    }

    fn loading(&self) -> bool {
        self.waiting
            && (self.online() || self.access == Access::Connecting)
            && self.location.as_str().starts_with("https://")
    }

    fn stop_visit(&mut self) {
        if !self.loading() {
            return;
        }
        self.request = None;
        self.warn("Loading stopped.");
    }

    fn has_preview(&self) -> bool {
        !self.page.is_empty()
            && matches!(
                self.interactive.source,
                Some(PageSource::Remote { .. } | PageSource::Passive { .. })
            )
    }

    fn read_text(&mut self, mode: Reading) {
        self.reading = mode;
        self.selected_link = None;
        self.interactive.reset(None);
        self.warning.clear();
        if mode != Reading::Fallback || !self.entry.focused {
            self.entry = Entry::new(self.location);
        }
        self.scroll = 0;
        self.waiting = false;
    }

    pub fn act(&mut self, action: Web, area: crate::ui::Rect) {
        if action == Web::ReloadOnce {
            self.reload_once();
            return;
        }
        if action == Web::Site {
            self.toggle_controls();
            return;
        }
        self.dismiss_controls();
        if matches!(
            action,
            Web::Stop | Web::Address | Web::Home | Web::Back | Web::Next | Web::Refresh
        ) {
            self.stop_visit();
        }
        match action {
            Web::Text if self.has_preview() => self.read_text(Reading::Text),
            Web::Address => {
                self.selected_link = None;
                self.interactive.send(PageInput::Blur);
                self.entry.focus();
            }
            Web::Visit => self.submit(),
            Web::Back | Web::Next if !self.waiting => {
                let next = if action == Web::Back {
                    self.position.saturating_sub(1)
                } else {
                    (self.position + 1).min(self.count - 1)
                };
                if next != self.position {
                    let dest = self.history[next];
                    self.navigate(dest.as_str(), false);
                    if self.warning.is_empty() {
                        self.position = next;
                    }
                }
            }
            Web::Home => self.navigate(HOME, true),
            Web::Scripts if matches!(self.interactive.source, Some(PageSource::File { .. })) => {
                if let Some(PageSource::File { scripts }) = self.interactive.source {
                    self.interactive
                        .reset(Some(PageSource::File { scripts: !scripts }));
                    self.scroll = 0;
                    self.warning.clear();
                    self.entry = Entry::new(self.location);
                }
            }
            Web::Extras if self.online() && self.native && !self.waiting => {
                let current = self.interactive.source;
                if let (
                    Some(allowed),
                    Some(PageSource::Remote { .. } | PageSource::Passive { .. }),
                ) = (self.interactive.external, current)
                {
                    self.interactive.reset(current);
                    self.interactive.external = Some(!allowed);
                    self.scroll = 0;
                    self.warning.clear();
                    self.entry = Entry::new(self.location);
                }
            }
            Web::Scripts if self.online() && self.native && !self.waiting => {
                if let Some(PageSource::Remote { scripts }) = self.interactive.source {
                    let external = self.interactive.external;
                    self.interactive
                        .reset(Some(PageSource::Remote { scripts: !scripts }));
                    self.interactive.external = external;
                    self.scroll = 0;
                    self.warning.clear();
                    self.entry = Entry::new(self.location);
                }
            }
            Web::Refresh => {
                let location = self.location;
                self.navigate(location.as_str(), false);
            }
            Web::CheckLink if !self.waiting => {
                self.request = Some(Text::from_str_lossy("HELLO"));
            }
            Web::Toggle => self.toggle_access(),
            Web::Link(index) => {
                if let Some(target) = Document(self.page.as_str()).link(index) {
                    let url = Address::from_str_lossy(target);
                    self.navigate(url.as_str(), true);
                }
            }
            Web::Scroll(delta) => {
                self.selected_link = None;
                self.entry = Entry::new(self.location);
                let (view, height) = if self.interactive.source.is_some() {
                    (interactive::surface(area), self.interactive.height)
                } else {
                    let view = draw::content(area);
                    (view, Document(self.page.as_str()).height(view.w))
                };
                self.scroll = self
                    .scroll
                    .saturating_add(delta)
                    .clamp(0, (height - view.h).max(0));
            }
            _ => (),
        }
    }

    pub fn key(&mut self, key: Key, area: crate::ui::Rect) -> crate::ui::Rect {
        if self.loading() && key == Key::Escape {
            self.stop_visit();
            return area;
        }
        if self.waiting {
            return crate::ui::Rect::default();
        }
        let previous = self.entry;
        if self.entry.edit(key) {
            if self.selected_link.take().is_some() {
                return area;
            }
            if previous.focused
                && !previous.selected
                && !previous.text.is_empty()
                && !self.entry.text.is_empty()
            {
                return draw::edit_damage(area, &previous, &self.entry);
            }
            return address_area(area);
        }
        match key {
            Key::Enter if self.entry.focused => self.act(Web::Visit, area),
            Key::Escape => {
                if self.selected_link.take().is_some() {
                    return area;
                }
                self.interactive.send(PageInput::Blur);
                self.entry = Entry::new(self.location);
                if self.warning.is_empty() {
                    return address_area(area);
                }
                self.warning.clear();
                if self.interactive.source.is_none() && self.page.is_empty() {
                    self.navigate(HOME, true);
                }
            }
            Key::Left | Key::Right
                if !self.entry.focused && self.interactive.painted && !self.interactive.editing =>
            {
                let delta = if key == Key::Left { -88 } else { 88 };
                let view = interactive::surface(area);
                self.interactive.left = (self.interactive.left + delta)
                    .clamp(0, (self.interactive.width - view.w).max(0));
            }
            Key::Up => self.act(Web::Scroll(-70), area),
            Key::Down => self.act(Web::Scroll(70), area),
            Key::PageDown | Key::Char(' ') if !self.entry.focused => {
                self.act(Web::Scroll(area.h - 156), area)
            }
            Key::PageUp => self.act(Web::Scroll(156 - area.h), area),
            Key::Function(5) => self.act(Web::Refresh, area),
            Key::Home if !self.entry.focused => {
                self.selected_link = None;
                self.scroll = 0;
                self.interactive.left = 0;
            }
            Key::End if !self.entry.focused => self.act(Web::Scroll(i32::MAX), area),
            _ => return crate::ui::Rect::default(),
        }
        area
    }
}

impl Desktop {
    pub fn web_home_submit(&mut self, query: &str) -> bool {
        let r = &mut self.reader;
        if r.interactive.source != Some(PageSource::Home)
            || !r.interactive.painted
            || !r.warning.is_empty()
            || r.waiting
            || r.entry.focused
            || query.trim().is_empty()
            || query.chars().any(char::is_control)
        {
            return false;
        }
        if query.len() > 480 {
            r.warn("This search is too long. Shorten it and try again.");
        } else {
            r.entry = Entry::new(Address::from_str_lossy(query));
            r.entry.focused = true;
            r.interactive.send(PageInput::Blur);
            r.submit();
        }
        self.invalidate(App::Browser);
        true
    }

    pub fn web_tracker_report<'a>(
        &mut self,
        count: u16,
        rules: impl Iterator<Item = (&'a str, u16)>,
    ) -> bool {
        if self.reader.trackers.total != count
            && self.reader.location.as_str().starts_with("https://")
        {
            self.reader.trackers = protection::Summary::new(count, rules);
            let window = self.windows.window(App::Browser);
            if window.open {
                let area = super::chrome::content(window.bounds);
                self.damage.add(
                    if self.reader.interactive.controls.is_some() || !self.reader.warning.is_empty()
                    {
                        area
                    } else {
                        footer(area)
                    },
                );
            }
            return true;
        }
        false
    }

    pub fn web_loading(&self) -> bool {
        self.reader.waiting && self.windows.window(App::Browser).open
    }

    pub fn web_document(
        &mut self,
        url: &str,
        passive: bool,
        images: bool,
        has_assets: bool,
    ) -> Option<Viewport> {
        let r = &mut self.reader;
        if !self.windows.window(App::Browser).open
            || !r.online()
            || !r.native
            || !r.waiting
            || !url.starts_with("https://")
            || url.len() > 480
            || !url.bytes().all(|b| b.is_ascii_graphic())
        {
            return None;
        }
        r.location = Address::from_str_lossy(url);
        r.entry = Entry::new(r.location);
        r.history[r.position] = r.location;
        r.interactive.remote(passive, images, has_assets);
        r.waiting = false;
        r.scroll = 0;
        r.warning.clear();
        self.invalidate(App::Browser);
        self.web_viewport()
    }

    pub fn web_preview(&mut self, records: &str) {
        let r = &mut self.reader;
        if matches!(
            r.interactive.source,
            Some(PageSource::Remote { .. } | PageSource::Passive { .. })
        ) && !records.is_empty()
            && records.len() <= MAX_PAGE
        {
            r.page = Text::from_str_lossy(records);
        }
    }

    pub fn web_request(&mut self) -> Option<Text<512>> {
        self.reader.request.take()
    }

    pub fn web_result(&mut self, body: &str) {
        self.reader.response(body);
        self.damage.add(self.network_icon());
        self.invalidate(App::Browser);
        self.invalidate(App::Devices);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_permissions_can_be_disabled_independently_per_document() {
        let mut b = Browser::default();
        let area = crate::ui::Rect::new(0, 0, 800, 550);
        b.response("STATUS\t1\tnative\n");
        b.location = Address::from_str_lossy("https://example.org/");
        b.interactive
            .reset(Some(PageSource::Remote { scripts: false }));
        b.act(Web::Extras, area);
        assert!(b.interactive.external.is_none());
        b.interactive.external = Some(false);
        b.act(Web::Scripts, area);
        assert_eq!(b.interactive.external, Some(false));
        b.act(Web::Extras, area);
        assert_eq!(b.interactive.external, Some(true));
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: true })
        );
        b.act(Web::Scripts, area);
        assert_eq!(b.interactive.external, Some(true));
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: false })
        );
        assert!(b.request.is_none());
        b.act(Web::Refresh, area);
        assert!(b.waiting && b.interactive.external.is_none() && b.interactive.source.is_none());
        b.act(Web::Scripts, area);
        b.act(Web::Extras, area);
        assert!(b.interactive.external.is_none() && b.interactive.source.is_none());
    }

    #[test]
    fn only_a_user_submission_can_search() {
        let mut b = Browser::default();
        let area = crate::ui::Rect::new(0, 0, 800, 550);
        b.response("STATUS\t0\tnative\n");
        b.act(Web::Address, area);
        for ch in "Rust & café".chars() {
            b.key(Key::Char(ch), area);
        }
        assert!(b.request.is_none());
        b.key(Key::Enter, area);
        assert_eq!(b.request.take().unwrap().as_str(), "ON");
        assert!(b.loading());
        b.response("STATUS\t1\tnative\n");
        let query = "https://lite.duckduckgo.com/lite/?q=Rust+%26+caf%C3%A9";
        assert_eq!(
            b.request.take().unwrap().as_str(),
            std::format!("GET {query}")
        );
        b.response(&std::format!(
            "PAGE\t{query}\nL\thttps://example.org/\tExample"
        ));
        b.act(Web::Link(0), area);
        assert_eq!(
            b.request.take().unwrap().as_str(),
            "GET https://example.org/"
        );
        b.response("ERROR\tHTTP 404");
        b.act(Web::Back, area);
        assert_eq!(
            b.request.take().unwrap().as_str(),
            std::format!("GET {query}")
        );
        b.act(Web::Toggle, area);
        assert!(b.history.iter().all(|loc| loc.as_str() == HOME));
    }

    #[test]
    fn pending_navigation_can_be_stopped_or_replaced_from_the_keyboard() {
        let mut b = Browser::default();
        let area = crate::ui::Rect::new(0, 0, 800, 550);
        b.response("STATUS\t1\tnative\n");
        b.navigate("https://www.example.org/", true);
        assert!(b.loading());
        b.key(Key::Escape, area);
        assert!(!b.waiting && b.request.is_none());
        b.act(Web::Refresh, area);
        assert!(b.request.take().is_some());
        b.act(Web::Address, area);
        for c in "other topic".chars() {
            b.key(Key::Char(c), area);
        }
        b.key(Key::Enter, area);
        assert!(b
            .request
            .take()
            .unwrap()
            .as_str()
            .ends_with("?q=other+topic"));
        b.act(Web::Back, area);
        assert_eq!(
            b.request.take().unwrap().as_str(),
            "GET https://www.example.org/"
        );
    }

    #[test]
    fn losing_the_page_does_not_replace_a_partially_typed_address() {
        let mut b = Browser::default();
        let area = crate::ui::Rect::new(0, 0, 810, 550);
        b.response("STATUS\t1\tnative");
        b.location = Address::from_str_lossy("https://old.example/");
        b.entry = Entry::new(b.location);
        b.interactive.remote(true, true, true);
        b.page = Text::from_str_lossy("H\tPrevious page");
        b.act(Web::Address, area);
        for c in "new.example/".chars() {
            b.key(Key::Char(c), area);
        }
        b.read_text(Reading::Fallback);
        assert!(b.entry.focused);
        assert!(b.request.is_none());
        for c in "news".chars() {
            b.key(Key::Char(c), area);
        }
        b.key(Key::Enter, area);
        assert_eq!(
            b.request.take().unwrap().as_str(),
            "GET https://new.example/news"
        );
    }

    #[test]
    fn text_view_discards_the_process_without_reloading_or_granting_scripts() {
        let mut b = Browser::default();
        let area = crate::ui::Rect::new(0, 0, 800, 550);
        b.response("STATUS\t1\tnative\n");
        b.location = Address::from_str_lossy("https://www.example.org/");
        b.interactive
            .reset(Some(PageSource::Remote { scripts: true }));
        b.page = Text::from_str_lossy("H\tPage\nP\tHello");
        b.act(Web::Text, area);
        assert_eq!(b.reading, Reading::Text);
        assert!(b.interactive.source.is_none() && b.request.is_none());
        b.act(Web::Refresh, area);
        assert!(b.page.is_empty());
        assert_eq!(
            b.request.take().unwrap().as_str(),
            "GET https://www.example.org/"
        );
    }

    #[test]
    fn script_controls_are_bound_to_the_current_page() {
        let mut b = Browser::default();
        let area = crate::ui::Rect::new(0, 0, 800, 550);
        b.response("STATUS\t1\tnative\n");
        b.location = Address::from_str_lossy("https://www.example.org/");
        b.interactive
            .reset(Some(PageSource::Remote { scripts: false }));
        let revision = b.interactive.revision;
        b.act(Web::Scripts, area);
        assert!(b.request.is_none() && !b.waiting);
        assert_ne!(revision, b.interactive.revision);
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: true })
        );
        b.act(Web::Scripts, area);
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: false })
        );
        b.act(Web::Scripts, area);
        b.act(Web::Refresh, area);
        assert!(b.interactive.source.is_none() && b.loading());
        b.response("ERROR\tHTTP 404");
        b.interactive
            .reset(Some(PageSource::Passive { images: true }));
        b.act(Web::Scripts, area);
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Passive { images: true })
        );
    }

    #[test]
    fn closing_drops_history_and_pending_requests() {
        let mut b = Browser::default();
        b.response("STATUS\t1\tnative\n");
        b.navigate("https://www.example.org/", true);
        b.disconnect();
        assert_eq!(b.request.take().unwrap().as_str(), "OFF");
        assert!(!b.online());
        assert_eq!(b.location.as_str(), HOME);
        assert!(b.history.iter().all(|loc| loc.as_str() == HOME));
        b.response("STATUS\t0\tnative\n");
        b.disconnect();
        assert!(b.request.is_none());
    }

    #[test]
    fn report_only_bounded_numeric_wifi_quality() {
        let mut reader = Browser::default();
        reader.response("STATUS\t0\twifi\t82\n");
        assert!(reader.connection().as_str().contains("82%"));
        assert!(!reader.online());
        reader.response("STATUS\t1\twifi\t250\n");
        assert_eq!(reader.status(), "Wi-Fi");
        reader.response("STATUS\t1\tethernet\t81\n");
        assert_eq!(reader.status(), "Ethernet");
        reader.response("STATUS\t1\tname-supplied-by-driver\n");
        assert!(!reader.connection().as_str().contains("name-supplied"));
    }
}
