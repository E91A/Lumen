use super::{App, Browser, Desktop};
use crate::{
    input::{Key, Stroke},
    ui::{Point, Rect},
};
use lumen_page_wire::{Frame, Item};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSource {
    Home,
    Converter,
    File { scripts: bool },
    Passive { images: bool },
    Remote { scripts: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub revision: u64,
    pub source: PageSource,
    pub width: i32,
    pub height: i32,
    pub dark: bool,
    pub web_french: bool,
    pub visible: bool,
    pub external: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageInput {
    Click(u16, Option<u16>, Point),
    Hover(u16, Point),
    Key(Stroke),
    Blur,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Queued {
    input: PageInput,
    after_focus: bool,
}

pub(super) struct Interactive {
    pub source: Option<PageSource>,

    pub external: Option<bool>,
    pub revision: u64,
    pub painted: bool,
    pub height: i32,
    pub width: i32,
    pub left: i32,
    pub editing: bool,
    pub focus: u16,
    pub keyboard: u16,
    pub tab_pending: bool,
    edit_pending: bool,
    pub form_blocked: bool,
    pub controls: Option<super::controls::Setting>,
    pub language: Option<super::language::Choice>,
    pub scripts_stopped: bool,
    pub hovered: u16,
    pub(super) regions: super::regions::Regions,
    offsets: super::regions::ScrollOffsets,
    events: [Option<Queued>; 32],
    count: usize,
}

impl Default for Interactive {
    fn default() -> Self {
        Self {
            source: Some(PageSource::Home),
            external: None,
            revision: 1,
            painted: false,
            height: 0,
            width: 0,
            left: 0,
            editing: false,
            focus: 0,
            keyboard: 0,
            tab_pending: false,
            edit_pending: false,
            form_blocked: false,
            controls: None,
            language: None,
            scripts_stopped: false,
            hovered: 0,
            regions: super::regions::Regions::default(),
            offsets: super::regions::ScrollOffsets::default(),
            events: [None; 32],
            count: 0,
        }
    }
}

impl Interactive {
    fn scripted(&self) -> bool {
        self.painted
            && matches!(
                self.source,
                Some(PageSource::Remote { scripts: true } | PageSource::File { scripts: true })
            )
    }

    pub(super) fn remote(&mut self, passive: bool, images: bool, has_assets: bool) {
        self.reset(Some(if passive {
            PageSource::Passive { images }
        } else {
            PageSource::Remote { scripts: true }
        }));
        self.external = has_assets.then_some(true);
    }

    pub fn reset(&mut self, source: Option<PageSource>) {
        *self = Self {
            source,
            revision: self.revision.wrapping_add(1),
            ..Self::default()
        };
    }

    fn retry_without_scripts(&mut self, revision: u64) -> bool {
        if self.revision != revision || self.source != Some(PageSource::Remote { scripts: true }) {
            return false;
        }
        let external = self.external;
        self.reset(Some(PageSource::Remote { scripts: false }));
        self.external = external;
        self.scripts_stopped = true;
        true
    }

    fn has_action(&self) -> bool {
        self.events[..self.count]
            .iter()
            .flatten()
            .any(|event| !matches!(event.input, PageInput::Hover(..)))
    }

    fn moving_focus(&self) -> bool {
        self.tab_pending
            || self.events[..self.count].iter().flatten().any(|entry| {
                matches!(
                    entry.input,
                    PageInput::Key(Stroke { key: Key::Tab, .. })
                        | PageInput::Click(..)
                        | PageInput::Blur
                )
            })
    }

    pub fn send(&mut self, event: PageInput) {
        if self.source.is_none() {
            return;
        }
        if !matches!(event, PageInput::Hover(..)) {
            self.form_blocked = false;
        }
        if matches!(event, PageInput::Blur | PageInput::Click(..)) {
            self.tab_pending = false;
            self.edit_pending = false;
            self.keyboard = 0;
        }
        if matches!(event, PageInput::Hover(..))
            && self.count > 0
            && matches!(
                self.events[self.count - 1],
                Some(Queued {
                    input: PageInput::Hover(..),
                    ..
                })
            )
        {
            self.events[self.count - 1] = Some(Queued {
                input: event,
                after_focus: false,
            });
        } else if self.count < self.events.len() {
            let after_focus = matches!(
                event,
                PageInput::Key(Stroke {
                    key: Key::Enter,
                    ..
                })
            ) && self.moving_focus();
            self.events[self.count] = Some(Queued {
                input: event,
                after_focus,
            });
            self.count += 1;
        }
    }

    pub(super) fn receive_focus(&mut self, target: u16, editing: bool) -> bool {
        let tab = core::mem::take(&mut self.tab_pending);
        let edit = core::mem::take(&mut self.edit_pending);
        let changed = self.focus != target;
        if changed {
            self.focus = target;
            self.keyboard = if tab { target } else { 0 };
        }
        self.editing = editing;
        target != 0 && (tab || edit && editing && !changed)
    }

    fn next(&mut self) -> Option<Queued> {
        self.tab_pending = false;
        self.edit_pending = false;
        if self.count == 0 {
            return None;
        }
        let event = self.events[0]?;
        self.events.copy_within(1..self.count, 0);
        self.count -= 1;
        self.events[self.count] = None;
        self.tab_pending = matches!(event.input, PageInput::Key(Stroke { key: Key::Tab, .. }));
        self.edit_pending = self.editing
            && matches!(
                event.input,
                PageInput::Key(Stroke {
                    key: Key::Char(_)
                        | Key::Backspace
                        | Key::Delete
                        | Key::Left
                        | Key::Right
                        | Key::Up
                        | Key::Down
                        | Key::Home
                        | Key::End,
                    ..
                })
            );
        if matches!(event.input, PageInput::Click(..) | PageInput::Blur) {
            self.keyboard = 0;
        }
        Some(event)
    }
}

pub(super) fn surface(area: Rect) -> Rect {
    area.at(0, 54, area.w, area.h - 92)
}

impl Browser {
    pub(super) fn target<'a>(
        &self,
        page: Option<Frame<'a>>,
        area: Rect,
        p: Point,
    ) -> Option<(u16, &'a str)> {
        let r = surface(area);
        if self.interactive.controls.is_some()
            || !self.interactive.painted
            || !r.contains(p)
            || !self.warning.is_empty()
        {
            return None;
        }
        if self.bar_at(area, p).is_some() {
            return None;
        }
        let x = self
            .interactive
            .left
            .min((self.interactive.width - r.w).max(0));
        let y = self.scroll.min((self.interactive.height - r.h).max(0));
        let frame = page?;
        if !frame.layered {
            return frame.target(p.x - r.x + x, p.y - r.y + y);
        }
        self.interactive.regions.project(r, x, y).target(frame, p)
    }

    fn follow(&mut self, url: &str) {
        let local = matches!(
            self.interactive.source,
            Some(PageSource::Home | PageSource::Converter)
        );
        if url.starts_with("https://") || local && url.starts_with("lumen://") {
            self.navigate(url, true);
        }
    }

    pub(in crate::desktop) fn page_key(
        &mut self,
        s: Stroke,
        page: Option<Frame<'_>>,
        area: Rect,
    ) -> Option<Rect> {
        if let Some(changed) = self.control_key(s, area) {
            return Some(changed);
        }
        if self.interactive.controls.is_some()
            || self.entry.focused
            || !self.warning.is_empty()
            || s.alt
            || self.waiting
        {
            return None;
        }
        let key = s.key;
        if self.interactive.source.is_none() && !s.ctrl {
            match key {
                Key::Tab => {
                    let view = super::draw::content(area);
                    let doc = super::Document(self.page.as_str());
                    let (i, y, h, full) = doc.cycle(view.w, self.selected_link, s.shift)?;
                    self.selected_link = Some(i);
                    self.scroll = super::damage::reveal(self.scroll, view.h, full, y, h);
                }
                Key::Enter => self.act(super::Web::Link(self.selected_link?), area),
                _ => return None,
            }
            return Some(area);
        }
        if !self.interactive.painted {
            return None;
        }
        let editing = self.interactive.editing;
        let moving = self.interactive.moving_focus();
        if s.ctrl && !(editing && matches!(key, Key::Char('a' | 'A'))) {
            return None;
        }
        let search = key == Key::Char('/')
            && matches!(
                self.interactive.source,
                Some(PageSource::Remote { scripts: true })
            );
        let to_page = search
            || key == Key::Tab
            || key == Key::Escape && !self.loading()
            || (editing || moving)
                && matches!(
                    key,
                    Key::Char(_)
                        | Key::Backspace
                        | Key::Delete
                        | Key::Enter
                        | Key::Left
                        | Key::Right
                        | Key::Up
                        | Key::Down
                        | Key::Home
                        | Key::End
                )
            || self.interactive.focus != 0 && matches!(key, Key::Enter | Key::Char(' '));
        if !to_page {
            let state = &mut self.interactive;
            if state.regions.covered() {
                let projection = state
                    .regions
                    .project(surface(area), state.left, self.scroll);
                if state.regions.scroll_keys(key, &projection) {
                    return Some(area);
                }
            }
            return None;
        }
        if key == Key::Enter && !moving && self.follow_key(page, area) {
            return Some(area);
        }
        let clear = self.interactive.form_blocked;
        self.interactive.send(PageInput::Key(s));
        Some(if clear {
            super::footer(area)
        } else {
            Rect::default()
        })
    }

    fn follow_key(&mut self, page: Option<Frame<'_>>, area: Rect) -> bool {
        if self.interactive.editing || self.interactive.keyboard == 0 {
            return false;
        }
        let Some(frame) = page else {
            return true;
        };
        let projected =
            self.interactive
                .regions
                .project(surface(area), self.interactive.left, self.scroll);
        let Some((visible, url)) = projected.focus(frame) else {
            return true;
        };
        if url.is_empty() {
            return false;
        }
        if frame.focus == self.interactive.keyboard
            && !visible.empty()
            && (!frame.layered
                || projected
                    .target(frame, visible.center())
                    .is_some_and(|(id, _)| id == frame.focus))
        {
            self.follow(url);
        }
        true
    }

    fn dequeue(&mut self, page: Option<Frame<'_>>, area: Rect, active: bool) -> Option<PageInput> {
        let entry = self.interactive.next()?;
        if entry.after_focus
            && (!active
                || self.entry.focused
                || self.waiting
                || !self.warning.is_empty()
                || self.follow_key(page, area))
        {
            return None;
        }
        Some(entry.input)
    }

    fn insertion(&self, page: Option<Frame<'_>>, view: Rect, point: Point, id: u16) -> Option<u16> {
        let projection = self
            .interactive
            .regions
            .project(view, self.interactive.left, self.scroll);
        let (r, start, font, label) = projection
            .items(page?)
            .filter_map(|(space, item)| {
                if let Item::Field {
                    area,
                    node,
                    start,
                    font,
                    label,
                    ..
                } = item
                {
                    if node == id && space.clip.contains(point) {
                        return Some((space.map(area), start, font, label));
                    }
                }
                None
            })
            .min_by_key(|(r, ..)| (point.y - (r.y + r.h / 2)).abs())?;
        let i = super::draw::FACES[usize::from(font)].caret_at(label, point.x - r.x);
        start.checked_add(u16::try_from(label[..i].encode_utf16().count()).ok()?)
    }

    pub(super) fn can_reload_page(&self) -> bool {
        self.has_controls()
            && self.interactive.painted
            && !self.entry.focused
            && self.interactive.source == Some(PageSource::Remote { scripts: true })
    }

    pub(in crate::desktop) fn click_page(&mut self, page: Option<Frame<'_>>, area: Rect, p: Point) {
        if self.dismiss_controls() {
            return;
        }
        self.entry = super::Entry::new(self.location);
        if self.begin_scroll(area, p) {
            return;
        }
        if let Some((id, url)) = self.target(page, area, p) {
            if !url.is_empty() {
                self.follow(url);
            } else {
                let view = surface(area);
                let caret = self.insertion(page, view, p, id);
                let client = Point::new(p.x - view.x, p.y - view.y);
                self.interactive.send(PageInput::Click(id, caret, client));
            }
        } else {
            self.interactive.send(PageInput::Blur);
        }
    }

    pub(in crate::desktop) fn page_hover(
        &mut self,
        page: Option<Frame<'_>>,
        area: Rect,
        p: Option<Point>,
    ) -> bool {
        let node = p
            .and_then(|point| self.target(page, area, point))
            .map_or(0, |t| t.0);
        if node == self.interactive.hovered {
            return false;
        }
        self.interactive.hovered = node;
        let view = surface(area);
        let client = p
            .filter(|_| node != 0)
            .map_or(Point::new(0, 0), |p| Point::new(p.x - view.x, p.y - view.y));
        self.interactive.send(PageInput::Hover(node, client));
        true
    }
}

impl Desktop {
    pub fn web_viewport(&self) -> Option<Viewport> {
        let w = self.windows.window(App::Browser);
        if !w.open {
            return None;
        }
        let r = surface(super::super::chrome::content(w.bounds));
        let state = &self.reader.interactive;
        Some(Viewport {
            revision: state.revision,
            source: state.source?,
            width: r.w,
            height: r.h,
            dark: self.profile.preferences.dark,
            web_french: self.profile.preferences.web_french,
            visible: w.visible(self.workspace()),
            external: state.external == Some(true),
        })
    }

    pub fn web_file(&mut self) {
        let r = &mut self.reader;
        if r.access == super::Access::Connecting {
            r.access = super::Access::Ready;
        }
        r.trackers = super::protection::Summary::default();
        r.location = super::Address::from_str_lossy("lumen://file");
        r.entry = super::Entry::new(r.location);
        r.interactive
            .reset(Some(PageSource::File { scripts: false }));
        r.scroll = 0;
        r.waiting = false;
        r.warning.clear();
        r.page.clear();
        r.reading = super::Reading::Original;
        r.request = None;

        r.set_history(r.location);
        self.windows.show(App::Browser);
        self.refresh();
    }

    pub fn web_scroll_to(&mut self, message: &str) -> bool {
        let area = surface(super::super::chrome::content(
            self.windows.window(App::Browser).bounds,
        ));
        let state = &mut self.reader.interactive;
        if !state.scripted() {
            return false;
        }
        let Some((id, p)) = super::regions::scroll_request(message) else {
            return false;
        };
        let moved = if id == 0 {
            if state.regions.covered() {
                return false;
            }
            let origin = Point::new(
                p.x.min((state.width - area.w).max(0)),
                p.y.min((state.height - area.h).max(0)),
            );
            let changed = (state.left, self.reader.scroll) != (origin.x, origin.y);
            state.left = origin.x;
            self.reader.scroll = origin.y;
            changed
        } else {
            let Some(r) = state.regions.get_mut(id) else {
                return false;
            };
            let origin = Point::new(p.x.min(r.limit.x), p.y.min(r.limit.y));
            let changed = r.offset != origin;
            r.offset = origin;
            changed
        };
        if moved {
            self.damage.add(area);
        }
        true
    }

    pub fn web_scroll(&mut self) -> Option<crate::fixed::Text<384>> {
        let state = &mut self.reader.interactive;
        if !state.scripted() {
            return None;
        }
        state
            .offsets
            .update(Point::new(state.left, self.reader.scroll), &state.regions)
    }

    pub fn web_input_pending(&self) -> bool {
        self.reader.interactive.has_action()
    }

    pub fn web_input(&mut self, page: Option<Frame<'_>>) -> Option<PageInput> {
        if self.reader.interactive.count == 0 {
            self.reader.interactive.tab_pending = false;
            self.reader.interactive.edit_pending = false;
            return None;
        }
        let active =
            self.active() == Some(App::Browser) && self.overlay == super::super::Overlay::None;
        let area = super::super::chrome::content(self.windows.window(App::Browser).bounds);
        let event = self.reader.dequeue(page, area, active);
        if event.is_none() {
            self.invalidate(App::Browser);
        }
        event
    }

    pub fn web_reload(&mut self) -> bool {
        if self.active() != Some(App::Browser)
            || !self.reader.can_reload_page()
            || self.reader.interactive.controls.is_some()
        {
            return false;
        }
        let address = self.reader.location;
        self.reader.navigate(address.as_str(), false);
        self.invalidate(App::Browser);
        true
    }

    pub fn web_address(&self) -> &str {
        self.reader.location.as_str()
    }

    pub fn web_retry_without_scripts(&mut self, revision: u64) -> Option<Viewport> {
        if self.reader.waiting || !self.reader.interactive.retry_without_scripts(revision) {
            return None;
        }
        self.reader.scroll = 0;
        self.invalidate(App::Browser);
        self.web_viewport()
    }

    pub fn web_failure(&mut self, error: &str) {
        if self.reader.has_preview() {
            self.reader.read_text(super::Reading::Fallback);
        } else {
            self.reader.interactive.reset(None);
            self.reader.warn(error);
        }
        self.invalidate(App::Browser);
    }

    pub fn reset_browser(&mut self) {
        self.reader.disconnect();
        self.invalidate(App::Browser);
    }
}

pub(super) fn hovered_url<'a>(frame: Frame<'a>, node: u16) -> Option<&'a str> {
    if node == 0 {
        return None;
    }
    frame.items().find_map(|i| match i {
        Item::Hit { node: id, url, .. } if id == node && !url.is_empty() => Some(url),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Font;
    use lumen_page_wire::{Bounds, Builder};

    const WINDOW: Rect = Rect::new(60, 40, 740, 490);

    fn stroke(key: Key, shift: bool) -> Stroke {
        Stroke {
            press: Default::default(),
            key,
            ctrl: false,
            shift,
            alt: false,
        }
    }

    #[test]
    fn search_tab_follows_records_only_on_enter_and_wraps() {
        let mut b = Browser::default();
        b.response("STATUS\t1\tnative\n");
        let body=std::format!("PAGE\thttps://lite.duckduckgo.com/lite/?q=test\nH\tResults\nL\thttps://one.example/\tResult one\nD\tone.example\nP\t{}\nL\tfile:///tmp/evil\tNo\nL\thttps://two.example/\tResult two\nD\ttwo.example", "words ".repeat(290));
        b.response(&body);
        for (shift, index) in [(false, 1), (false, 5), (false, 1), (true, 5)] {
            assert_eq!(
                b.page_key(stroke(Key::Tab, shift), None, WINDOW),
                Some(WINDOW)
            );
            assert_eq!(b.selected_link, Some(index));
            assert_eq!(b.scroll > 0, index == 5);
            assert!(b.request.is_none());
        }
        b.page_key(stroke(Key::Enter, false), None, WINDOW);
        assert!(b.selected_link.is_none());
        assert_eq!(b.request.unwrap().as_str(), "GET https://two.example/");
    }

    #[test]
    fn search_shortcut_reaches_scripts_but_never_steals_address_input() {
        let mut b = Browser::default();
        b.entry.focused = false;
        b.interactive
            .reset(Some(PageSource::Remote { scripts: true }));
        b.interactive.painted = true;
        let slash = stroke(Key::Char('/'), false);
        assert!(b
            .page_key(stroke(Key::Char('x'), false), None, WINDOW)
            .is_none());
        assert!(b.page_key(slash, None, WINDOW).is_some());
        assert_eq!(b.dequeue(None, WINDOW, true), Some(PageInput::Key(slash)));
        b.entry.focus();
        assert!(b.page_key(slash, None, WINDOW).is_none());
        b.entry.focused = false;
        b.interactive.source = Some(PageSource::Remote { scripts: false });
        assert!(b.page_key(slash, None, WINDOW).is_none());
        assert_eq!(b.dequeue(None, WINDOW, true), None);
    }

    #[test]
    fn only_queued_actions_take_priority_over_page_downloads() {
        let mut state = Interactive::default();
        let hover = PageInput::Hover(3, Point::new(4, 5));
        let click = PageInput::Click(3, None, Point::new(4, 5));
        assert!(!state.has_action());
        state.send(hover);
        assert!(!state.has_action());
        state.send(click);
        assert!(state.has_action());
        assert_eq!(state.next().unwrap().input, hover);
        assert!(state.has_action());
        assert_eq!(state.next().unwrap().input, click);
        assert!(!state.has_action());
        state.send(PageInput::Key(stroke(Key::Char('x'), false)));
        assert!(state.has_action());
        state.reset(Some(PageSource::Home));
        assert!(!state.has_action());
    }

    #[test]
    fn editing_reveals_automatic_focus_only_for_a_matching_keystroke() {
        let mut state = Interactive::default();
        assert!(!state.receive_focus(7, true));
        assert_eq!(state.keyboard, 0);
        let key = PageInput::Key(stroke(Key::Char('x'), false));
        state.send(key);
        assert_eq!(state.next().unwrap().input, key);
        assert!(state.receive_focus(7, true));
        assert!(!state.receive_focus(7, true));
        state.send(key);
        state.next().unwrap();
        assert!(!state.receive_focus(8, true));
        state.send(key);
        state.next().unwrap();
        state.send(PageInput::Blur);
        assert!(!state.receive_focus(8, true));
        state.next().unwrap();
        state.send(PageInput::Key(stroke(Key::Tab, false)));
        state.next().unwrap();
        assert!(state.receive_focus(9, false));
        assert_eq!(state.keyboard, 9);
        assert!(!state.receive_focus(9, false));
    }

    #[test]
    fn click_maps_glyphs_to_utf16_offsets_after_scrolling() {
        let mut b = Browser::default();
        b.interactive.painted = true;
        b.interactive.width = 1200;
        b.interactive.height = 920;
        b.interactive.left = 170;
        b.scroll = 210;
        let mut p = Builder::new(1200, 920, 0xffeeeeee, true, "").unwrap();
        let area = Bounds {
            x: 200,
            y: 230,
            w: 200,
            h: 26,
        };
        p.push(Item::Hit {
            area,
            node: 17,
            url: "",
        })
        .unwrap();
        p.push(Item::Field {
            area,
            node: 17,
            start: 7,
            color: 0xff111111,
            font: 5,
            label: "é🪴 next",
        })
        .unwrap();
        let data = p.finish().unwrap();
        let view = surface(WINDOW);
        let point = Point::new(view.x + 30 + Font::Text.width("é🪴"), view.y + 26);
        b.click_page(Frame::parse(&data), WINDOW, point);
        assert_eq!(
            b.interactive.next().map(|q| q.input),
            Some(PageInput::Click(
                17,
                Some(10),
                Point::new(point.x - view.x, 26)
            ))
        );
        b.interactive.editing = true;
        b.entry.focus();
        assert!(b
            .page_key(stroke(Key::Char('x'), false), Frame::parse(&data), WINDOW)
            .is_none());
        assert_eq!(b.interactive.next(), None);
    }

    #[test]
    fn recovery_is_bound_to_one_active_remote_document() {
        let mut state = Interactive::default();
        for source in [
            PageSource::Home,
            PageSource::Converter,
            PageSource::File { scripts: true },
            PageSource::Passive { images: true },
            PageSource::Remote { scripts: false },
        ] {
            state.reset(Some(source));
            assert!(!state.retry_without_scripts(state.revision));
            assert_eq!(state.source, Some(source));
        }
        for external in [None, Some(false), Some(true)] {
            state.remote(false, true, true);
            state.external = external;
            let revision = state.revision;
            state.send(PageInput::Click(1, None, Point::default()));
            assert!(!state.retry_without_scripts(revision - 1));
            assert_eq!(state.count, 1);
            assert!(state.retry_without_scripts(revision));
            assert_eq!(state.count, 0);
            assert_eq!(state.external, external);
            assert!(state.scripts_stopped);
            assert_eq!(state.source, Some(PageSource::Remote { scripts: false }));
            assert!(!state.retry_without_scripts(state.revision));
            state.remote(false, true, true);
            assert!(!state.scripts_stopped);
        }
    }

    #[test]
    fn typing_after_a_rejected_form_clears_the_status() {
        let mut b = Browser::default();
        b.entry.focused = false;
        b.interactive.editing = true;
        b.interactive.painted = true;
        b.interactive.form_blocked = true;
        let s = stroke(Key::Char('x'), false);
        assert_eq!(
            b.page_key(s, None, WINDOW),
            Some(super::super::footer(WINDOW))
        );
        assert!(!b.interactive.form_blocked);
        assert_eq!(b.page_key(s, None, WINDOW), Some(Rect::default()));
    }

    #[test]
    fn rapid_tab_then_enter_uses_the_last_delivered_focus() {
        let frame = |id, url: &str| {
            let mut list = Builder::new(740, 490, 0, false, "").unwrap();
            list.set_focus(id);
            list.push(Item::Hit {
                area: Bounds {
                    x: 20,
                    y: 20,
                    w: 100,
                    h: 28,
                },
                node: id,
                url,
            })
            .unwrap();
            list.finish().unwrap()
        };
        let first = frame(5, "https://previous.example/");
        let final_frame = frame(9, "https://current.example/");
        for active in [true, false] {
            let mut b = Browser::default();
            b.response("STATUS\t1\tnative\n");
            b.interactive
                .reset(Some(PageSource::Remote { scripts: false }));
            b.interactive.painted = true;
            b.interactive.keyboard = 5;
            b.interactive.focus = 5;
            for key in [Key::Tab, Key::Tab, Key::Enter] {
                assert!(b
                    .page_key(stroke(key, false), Frame::parse(&first), WINDOW)
                    .is_some());
            }
            assert!(b.request.is_none());
            for _ in 0..2 {
                assert_eq!(
                    b.dequeue(Frame::parse(&first), WINDOW, true),
                    Some(PageInput::Key(stroke(Key::Tab, false)))
                );
                assert!(b.interactive.tab_pending);
                b.interactive.tab_pending = false;
            }
            b.interactive.keyboard = 9;
            b.interactive.focus = 9;
            assert_eq!(b.dequeue(Frame::parse(&final_frame), WINDOW, active), None);
            assert_eq!(
                b.request.as_ref().map(|r| r.as_str()),
                active.then_some("GET https://current.example/")
            );
        }
    }

    #[test]
    fn immediate_typing_after_tab_survives_until_the_field_receives_focus() {
        let mut b = Browser::default();
        b.interactive.painted = true;
        let tab = stroke(Key::Tab, false);
        b.page_key(tab, None, WINDOW).unwrap();
        assert_eq!(b.dequeue(None, WINDOW, true), Some(PageInput::Key(tab)));
        let letter = stroke(Key::Char('u'), false);
        b.page_key(letter, None, WINDOW).unwrap();
        b.interactive.editing = true;
        assert_eq!(b.dequeue(None, WINDOW, true), Some(PageInput::Key(letter)));
    }

    #[test]
    fn keyboard_cannot_follow_a_hidden_link_or_an_untrusted_local_target() {
        let mut b = Browser::default();
        b.response("STATUS\t1\tnative\n");
        b.interactive
            .reset(Some(PageSource::Remote { scripts: true }));
        b.interactive.painted = true;
        b.interactive.keyboard = 9;
        b.interactive.focus = 9;
        let mut p = Builder::new(800, 1200, 0, false, "").unwrap();
        p.set_focus(9);
        let area = Bounds {
            x: 0,
            y: 800,
            w: 120,
            h: 24,
        };
        p.push(Item::Hit {
            area,
            node: 9,
            url: "https://other.example/",
        })
        .unwrap();
        let data = p.finish().unwrap();
        b.page_key(stroke(Key::Enter, false), Frame::parse(&data), WINDOW);
        assert!(b.request.is_none());
        b.follow("lumen://convert");
        assert_eq!(
            b.interactive.source,
            Some(PageSource::Remote { scripts: true })
        );
        b.scroll = 725;
        b.page_key(stroke(Key::Enter, false), Frame::parse(&data), WINDOW);
        assert_eq!(b.request.unwrap().as_str(), "GET https://other.example/");
    }
}
