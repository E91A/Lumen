mod paint;
mod secret;
#[cfg(test)]
mod tests;

use crate::{
    fixed::Text,
    input::{Key, Stroke},
    storage::Progress,
    ui::{Point, Rect},
};
use secret::Secret;

pub const MAX_DRIVES: usize = 8;
const VISIBLE: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Welcome,
    Choose,
    Confirm,
    Installing(Progress),
    Complete,
    Create,
    Repeat,
    Unlock,
    Working,
    Failure,
    Power,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    Probe,
    Live,
    Install(usize),
    Begin,
    Create,
    Unlock,
    Shutdown,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum DriveMode {
    #[default]
    Blank,
    DualGpt(u8),
    DualMbr(u8),
}

#[derive(Clone, Copy, Default)]
pub struct Choice {
    pub port: &'static str,
    pub model: Text<40>,
    pub mib: u64,
    pub free_mib: u64,
    pub mode: DriveMode,
    pub eligible: bool,
    pub slot: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Primary,
    Secondary,
    Select(usize),
    Power,
    Layout,
    Up,
    Down,
}

pub struct Setup {
    page: Page,
    return_to: Page,
    choices: [Choice; MAX_DRIVES],
    count: usize,
    selected: usize,
    offset: usize,
    secondary: bool,
    french: bool,
    entry: Secret,
    first: Secret,
    error: &'static str,
}

impl Setup {
    pub fn new(page: Page) -> Self {
        Self {
            page,
            return_to: page,
            choices: [Choice::default(); MAX_DRIVES],
            count: 0,
            selected: 0,
            offset: 0,
            secondary: false,
            french: false,
            entry: Secret::default(),
            first: Secret::default(),
            error: "",
        }
    }

    pub fn french(&self) -> bool {
        self.french
    }

    pub fn set_french(&mut self, french: bool) {
        self.french = french;
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn secret(&self) -> &[u8] {
        self.entry.expose()
    }

    pub fn wipe(&mut self) {
        self.entry.clear();
        self.first.clear();
    }

    pub fn progress(&mut self, state: Progress) {
        self.page = Page::Installing(state);
    }

    pub fn complete(&mut self) {
        self.change(Page::Complete);
    }

    pub fn profile(&mut self, fresh: bool) {
        self.change(if fresh { Page::Create } else { Page::Unlock });
    }

    pub fn failure(&mut self, reason: &'static str) {
        self.change(Page::Failure);
        self.error = reason;
    }

    pub fn again(&mut self, reason: &'static str) {
        self.change(Page::Unlock);
        self.error = reason;
    }

    pub fn drives(&mut self, choices: &[Choice]) {
        self.change(Page::Choose);
        self.count = choices.len().min(MAX_DRIVES);
        self.choices[..self.count].copy_from_slice(&choices[..self.count]);
        self.selected = choices[..self.count]
            .iter()
            .position(|c| c.eligible)
            .unwrap_or(0);
        self.offset = self.selected.saturating_sub(VISIBLE - 1);
    }

    fn change(&mut self, page: Page) {
        self.wipe();
        self.page = page;
        self.error = "";
        self.secondary = false;
    }

    fn choose(&mut self, n: usize) {
        if n >= self.count {
            return;
        }
        self.selected = n;
        if n < self.offset {
            self.offset = n;
        }
        if n >= self.offset + VISIBLE {
            self.offset = n + 1 - VISIBLE;
        }
        self.secondary = false;
        self.error = "";
    }

    fn ready(&self) -> bool {
        self.selected < self.count && self.choices[self.selected].eligible
    }

    fn typing(&self) -> bool {
        matches!(
            self.page,
            Page::Create | Page::Repeat | Page::Unlock | Page::Confirm
        )
    }

    fn busy(&self) -> bool {
        matches!(self.page, Page::Installing(_) | Page::Working)
    }

    fn primary(&mut self) -> Option<Request> {
        match self.page {
            Page::Welcome => return Some(Request::Probe),
            Page::Choose if self.ready() => self.change(Page::Confirm),
            Page::Choose => self.error = "Choose a blank or dual-boot drive to continue.",
            Page::Confirm
                if self.ready() && self.entry.expose().eq_ignore_ascii_case(b"install") =>
            {
                let slot = self.choices[self.selected].slot;
                self.change(Page::Installing(Progress::Checking(0)));
                return Some(Request::Install(slot));
            }
            Page::Confirm => self.error = "Type INSTALL to confirm the selected drive.",
            Page::Complete => return Some(Request::Begin),
            Page::Create if self.entry.valid() => {
                self.first = core::mem::take(&mut self.entry);
                self.page = Page::Repeat;
                self.error = "";
            }
            Page::Create => self.error = "Use at least 12 characters, including a non-space.",
            Page::Repeat if self.entry.matches(&self.first) => {
                self.first.clear();
                self.page = Page::Working;
                self.error = "";
                return Some(Request::Create);
            }
            Page::Repeat => {
                self.entry.clear();
                self.error = "The passphrases differ. Try again.";
            }
            Page::Unlock if self.entry.valid() => {
                self.page = Page::Working;
                self.error = "";
                return Some(Request::Unlock);
            }
            Page::Unlock => self.error = "Enter your Lumen passphrase.",
            Page::Failure => return Some(Request::Live),
            Page::Power => {
                self.wipe();
                return Some(Request::Shutdown);
            }
            Page::Installing(_) | Page::Working => (),
        }
        None
    }

    fn power(&mut self) {
        self.return_to = match self.page {
            Page::Repeat => Page::Create,
            page => page,
        };
        self.change(Page::Power);
        self.secondary = true;
    }

    fn secondary(&mut self) -> Option<Request> {
        match self.page {
            Page::Welcome => return Some(Request::Live),
            Page::Choose => self.change(Page::Welcome),
            Page::Confirm => self.change(Page::Choose),
            Page::Repeat => self.change(Page::Create),
            Page::Power => self.change(self.return_to),
            Page::Complete | Page::Create | Page::Unlock | Page::Failure => self.power(),
            _ => (),
        }
        None
    }

    fn act(&mut self, action: Action) -> Option<Request> {
        if self.busy() {
            return None;
        }
        match action {
            Action::Primary => return self.primary(),
            Action::Secondary => return self.secondary(),
            Action::Select(n) => self.choose(n),
            Action::Power if self.page != Page::Power => self.power(),
            Action::Layout => {
                self.french = !self.french;
                self.wipe();
                if self.page == Page::Repeat {
                    self.page = Page::Create;
                }
                self.error = "";
            }
            Action::Up => self.choose(self.selected.saturating_sub(1)),
            Action::Down => self.choose(self.selected + 1),
            _ => (),
        }
        None
    }

    pub fn key(&mut self, s: Stroke) -> Option<Request> {
        if self.busy() || s.alt {
            return None;
        }
        match s.key {
            Key::Function(2) => return self.act(Action::Layout),
            Key::Escape => {
                if self.page != Page::Welcome {
                    return self.secondary();
                }
            }
            Key::Tab => self.secondary = !self.secondary,
            Key::Up | Key::Down if self.page == Page::Choose => {
                return self.act(if s.key == Key::Up {
                    Action::Up
                } else {
                    Action::Down
                });
            }
            Key::Up | Key::Left => self.secondary = false,
            Key::Down | Key::Right => self.secondary = true,
            Key::Enter => {
                return self.act(if self.secondary {
                    Action::Secondary
                } else {
                    Action::Primary
                })
            }
            Key::Backspace if self.typing() => {
                if s.ctrl {
                    self.entry.clear();
                } else {
                    self.entry.pop();
                }
                self.error = "";
                self.secondary = false;
            }
            Key::Char(c) if self.typing() && !s.ctrl => {
                self.secondary = false;
                self.error = if !self.entry.push(c) {
                    "Use up to 96 printable ASCII characters."
                } else {
                    ""
                };
            }
            _ => (),
        }
        None
    }

    pub fn click(&mut self, bounds: Rect, point: Point) -> Option<Request> {
        let action = self.hit(bounds, point)?;
        self.act(action)
    }

    pub fn wheel(&mut self, delta: i32) {
        if self.page == Page::Choose && delta != 0 {
            self.act(if delta < 0 { Action::Down } else { Action::Up });
        }
    }
}
