use super::{Action, DriveMode, Page, Setup, VISIBLE};
use crate::{
    storage::Progress,
    text,
    ui::{
        theme::{INK, ORANGE},
        Canvas, Font, Icon, Point, Rect, Symbol, Theme,
    },
};

const T: Theme = Theme::DARK;

struct Layout {
    page: Rect,
    origin: Rect,
    primary: Rect,
    secondary: Rect,
    power: Rect,
    layout: Rect,
}
impl Layout {
    fn new(bounds: Rect, welcome: bool) -> Self {
        let width = (bounds.w * 45 / 100).clamp(546, 636);
        let x = (width - 432) / 2;
        let y = (bounds.h - 398) / 2 + if welcome { 14 } else { 0 };
        let origin = Rect::new(x, y, 432, 398);
        let controls = if welcome { 205 } else { 293 };
        Self {
            page: bounds.at(0, 0, width, bounds.h),
            origin,
            primary: origin.at(0, controls, 432, 46),
            secondary: origin.at(0, controls + 58, 432, 46),
            power: Rect::new(x - 8, bounds.h - 72, 128, 40),
            layout: Rect::new(x + 219, bounds.h - 72, 221, 40),
        }
    }

    fn row(&self, i: usize) -> Rect {
        self.origin.at(0, 106 + 49 * i as i32, 394, 45)
    }

    fn scroll(&self, i: i32) -> Rect {
        self.origin.at(399, 106 + i * 98, 33, 45)
    }
}

impl Setup {
    pub(super) fn hit(&self, bounds: Rect, point: Point) -> Option<Action> {
        if self.busy() {
            return None;
        }
        let l = Layout::new(bounds, self.page == Page::Welcome);
        if self.page == Page::Choose {
            for i in 0..VISIBLE {
                if i + self.offset < self.count && l.row(i).contains(point) {
                    return Some(Action::Select(i + self.offset));
                }
            }
            if self.count > VISIBLE {
                if l.scroll(0).contains(point) {
                    return Some(Action::Up);
                }
                if l.scroll(1).contains(point) {
                    return Some(Action::Down);
                }
            }
        }
        [
            (l.primary, Action::Primary),
            (l.secondary, Action::Secondary),
            (l.power, Action::Power),
            (l.layout, Action::Layout),
        ]
        .into_iter()
        .find(|(r, _)| r.contains(point))
        .map(|(_, a)| a)
    }

    pub fn redraw_hover(&self, bounds: Rect, a: Point, b: Point) -> bool {
        self.hit(bounds, a) != self.hit(bounds, b)
    }

    pub fn panel(&self, bounds: Rect) -> Rect {
        Layout::new(bounds, false).page
    }

    pub fn draw(&self, c: &mut Canvas<'_>, bounds: Rect, point: Point) {
        let welcome = self.page == Page::Welcome;
        let l = Layout::new(bounds, welcome);
        let hot = self.hit(bounds, point);
        let r = l.origin;
        c.fill(l.page, 0x101011);
        c.fill(l.page.at(l.page.w - 1, 0, 1, l.page.h), 0x302c2a);
        let y = 48;
        c.icon(Icon::Logo, r.x, y, 32);
        c.text(r.x + 46, y + 3, "Lumen", Font::Large, T.ink);
        let (heading, first, second, go, back) = match self.page {
            Page::Welcome => (
                "Welcome to Lumen",
                "Install standalone or dual-boot alongside another OS,",
                "or explore the desktop without saving to disk.",
                "Install Lumen",
                "Try without installing",
            ),
            Page::Choose => (
                "Choose a drive",
                "Select a blank drive or a GPT/MBR drive with free",
                "space. Existing OS partitions stay untouched.",
                "Continue",
                "Back",
            ),
            Page::Confirm => {
                let mode = self.choices[self.selected].mode;
                match mode {
                    DriveMode::Blank => (
                        "Confirm installation",
                        "Lumen will create hybrid BIOS/UEFI boot and private",
                        "data partitions on this blank drive.",
                        "Check and install",
                        "Choose another drive",
                    ),
                    DriveMode::DualGpt(_) | DriveMode::DualMbr(_) => (
                        "Confirm dual-boot install",
                        "Lumen will install strictly into unallocated space",
                        "and keep existing OS partitions untouched.",
                        "Install alongside OS",
                        "Choose another drive",
                    ),
                }
            }
            Page::Installing(Progress::Checking(_)) => (
                "Checking the drive",
                "Lumen is looking for existing data.",
                "Press Esc to cancel before copying begins.",
                "",
                "",
            ),
            Page::Installing(Progress::Copying(_)) => (
                "Installing Lumen",
                "Copying the kernel, desktop and built-in apps.",
                "Keep this PC turned on.",
                "",
                "",
            ),
            Page::Installing(Progress::Verifying) => (
                "Finishing up",
                "Verifying the system files and partition tables.",
                "Keep this PC turned on.",
                "",
                "",
            ),
            Page::Complete => (
                "Lumen is installed",
                "Set up your profile now. Before the next boot,",
                "remove the installation media.",
                "Set up my profile",
                "Shut down",
            ),
            Page::Create => (
                "Create a passphrase",
                "Use at least 12 characters. Your passphrase protects",
                "your notes and settings on this drive.",
                "Continue",
                "Shut down",
            ),
            Page::Repeat => (
                "Confirm passphrase",
                "Enter the same passphrase again.",
                "Keep a copy somewhere safe. There is no reset key.",
                "Create encrypted profile",
                "Back",
            ),
            Page::Unlock => (
                "Welcome back",
                "Enter your passphrase to unlock this Lumen profile.",
                "",
                "Unlock",
                "Shut down",
            ),
            Page::Working => (
                "Opening your profile",
                "Preparing your encrypted storage…",
                "",
                "",
                "",
            ),
            Page::Failure => (
                "Drive unavailable",
                self.error,
                "Your existing files have not been opened.",
                "Try without saving",
                "Shut down",
            ),
            Page::Power => (
                "Shut down?",
                "This will turn off your computer.",
                "",
                "Shut down",
                "Cancel",
            ),
        };
        let face = if Font::Hero.width(heading) > r.w {
            Font::Display
        } else {
            Font::Hero
        };
        c.text(r.x, r.y, heading, face, T.ink);
        c.truncate(r.at(0, 53, r.w, 23), first, Font::Medium, T.body);
        c.truncate(r.at(0, 76, r.w, 23), second, Font::Medium, T.body);
        match self.page {
            Page::Installing(status) => {
                let n = match status {
                    Progress::Checking(n) | Progress::Copying(n) => n,
                    Progress::Verifying => 100,
                };
                c.round(r.at(0, 155, r.w, 6), 3, T.line);
                if n > 0 {
                    c.round(r.at(0, 155, r.w * i32::from(n) / 100, 6), 3, ORANGE);
                }
                c.text(
                    r.x,
                    r.y + 177,
                    text!(8, "{}%", n).as_str(),
                    Font::Strong,
                    T.body,
                );
            }
            Page::Choose => {
                if self.count == 0 {
                    c.text(
                        r.x,
                        r.y + 149,
                        "No supported drives were found.",
                        Font::Strong,
                        T.body,
                    );
                    c.text(
                        r.x,
                        r.y + 175,
                        "Go back to try Lumen without saving.",
                        Font::Text,
                        T.muted,
                    );
                }
                for (i, drive) in self.choices[..self.count]
                    .iter()
                    .enumerate()
                    .skip(self.offset)
                    .take(VISIBLE)
                {
                    let row = l.row(i - self.offset);
                    let selected = i == self.selected;
                    let hovered = hot == Some(Action::Select(i));
                    let enabled = selected && drive.eligible;
                    c.border(
                        row,
                        7,
                        if enabled {
                            ORANGE
                        } else if selected {
                            T.muted
                        } else {
                            T.line
                        },
                        if enabled {
                            0x2d1f1a
                        } else if hovered {
                            T.hover
                        } else {
                            T.control
                        },
                    );
                    let title = text!(80, "{}   ·   {}", drive.port, drive.model);
                    c.truncate(
                        row.at(13, 2, row.w - 118, 23),
                        title.as_str(),
                        Font::Strong,
                        T.ink,
                    );
                    let size = match drive.mode {
                        DriveMode::Blank => text!(48, "{} MiB", drive.mib),
                        DriveMode::DualGpt(n) => {
                            text!(48, "{} MiB · Keep {} GPT part(s)", drive.free_mib, n)
                        }
                        DriveMode::DualMbr(n) => {
                            text!(48, "{} MiB · Keep {} MBR part(s)", drive.free_mib, n)
                        }
                    };
                    c.text(row.x + 13, row.y + 24, size.as_str(), Font::Small, T.muted);
                    let badge = if !drive.eligible {
                        "Unavailable"
                    } else {
                        match drive.mode {
                            DriveMode::Blank => "Check drive",
                            DriveMode::DualGpt(_) => "Dual GPT",
                            DriveMode::DualMbr(_) => "Dual MBR",
                        }
                    };
                    c.label(
                        row.at(row.w - 107, 0, 103, row.h),
                        badge,
                        Font::SmallBold,
                        if drive.eligible { T.accent } else { T.muted },
                    );
                }
                if self.count > VISIBLE {
                    for (n, icon) in [Symbol::Up, Symbol::Down].into_iter().enumerate() {
                        c.symbol(icon, l.scroll(n as i32), 18, T.ink);
                    }
                }
            }
            Page::Confirm => {
                let drive = self.choices[self.selected];
                let info = text!(
                    100,
                    "{}   ·   {}   ·   {} MiB",
                    drive.port,
                    drive.model,
                    drive.mib
                );
                c.truncate(r.at(0, 119, r.w, 25), info.as_str(), Font::Strong, T.ink);
                c.text(
                    r.x,
                    r.y + 163,
                    "Type INSTALL to continue",
                    Font::Text,
                    T.body,
                );
                self.entry_field(c, r.at(0, 192, r.w, 48), false);
            }
            Page::Create | Page::Repeat | Page::Unlock => {
                c.text(r.x, r.y + 133, "Passphrase", Font::Strong, T.ink);
                self.entry_field(c, r.at(0, 161, r.w, 48), true);
                if self.page == Page::Create {
                    c.text(
                        r.x,
                        r.y + 220,
                        "Letters, numbers, spaces and printable ASCII symbols.",
                        Font::Small,
                        T.muted,
                    );
                }
            }
            Page::Complete => {
                c.symbol(Symbol::Check, r.at(0, 143, 24, 32), 22, T.good);
                c.text(
                    r.x + 35,
                    r.y + 151,
                    "System files verified",
                    Font::Strong,
                    T.good,
                );
            }
            _ => (),
        }
        if self.busy() {
            return;
        }
        if !self.error.is_empty() && self.page != Page::Failure {
            c.truncate(r.at(0, 257, r.w, 26), self.error, Font::Text, T.bad);
        }
        let enabled = self.page != Page::Choose || self.ready();
        let bright = if hot == Some(Action::Primary) {
            0xff8049
        } else {
            ORANGE
        };
        c.round(l.primary, 8, if enabled { bright } else { T.control });
        c.label(
            l.primary,
            go,
            Font::Strong,
            if enabled { INK } else { T.muted },
        );
        if enabled && !self.secondary {
            c.symbol(Symbol::Next, l.primary.at(r.w - 41, 0, 26, 46), 18, INK);
        }
        c.border(
            l.secondary,
            8,
            if self.secondary { T.accent } else { T.line },
            if hot == Some(Action::Secondary) {
                T.hover
            } else {
                0x161617
            },
        );
        c.label(l.secondary, back, Font::Strong, T.body);
        if hot == Some(Action::Power) {
            c.round(l.power, 7, T.control);
        }
        c.symbol(Symbol::Power, l.power.at(8, 0, 24, 40), 18, T.muted);
        c.text(l.power.x + 40, l.power.y + 12, "Power", Font::Body, T.body);
        let layout = if self.french {
            "Français  ·  AZERTY"
        } else {
            "English  ·  US"
        };
        if hot == Some(Action::Layout) {
            c.round(l.layout, 7, T.control);
        }
        let start = l.layout.right() - Font::Body.width(layout) - 57;
        c.symbol(
            Symbol::Keyboard,
            Rect::new(start - 33, l.layout.y, 24, 40),
            18,
            T.body,
        );
        c.text(start, l.layout.y + 12, layout, Font::Body, T.body);
        c.border(l.layout.at(l.layout.w - 42, 9, 32, 22), 4, T.line, 0x19191b);
        c.label(
            l.layout.at(l.layout.w - 42, 9, 32, 22),
            "F2",
            Font::Small,
            T.muted,
        );
    }

    fn entry_field(&self, c: &mut Canvas<'_>, r: Rect, private: bool) {
        c.border(
            r,
            7,
            if self.secondary { T.line } else { T.accent },
            0x1d1d1f,
        );
        let end = if private {
            c.symbol(Symbol::Lock, r.at(13, 0, 22, r.h), 18, T.muted);
            let visible = self.entry.len().min(35) as i32;
            for i in 0..visible {
                c.dot(r.x + 49 + 10 * i, r.center().y, 3, T.ink);
            }
            r.x + 45 + 10 * visible
        } else {
            let value = core::str::from_utf8(self.entry.expose()).unwrap_or("");
            c.truncate(r.at(14, 0, r.w - 28, r.h), value, Font::Medium, T.ink);
            r.x + 14 + Font::Medium.width(value).min(r.w - 28)
        };
        if !self.secondary {
            c.fill(Rect::new(end + 1, r.y + 14, 1, 20), T.accent);
        }
    }
}
