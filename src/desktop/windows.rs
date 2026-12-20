use super::{Slot, TASK_LIMIT};
use crate::ui::{Point, Rect, Symbol};

pub const RAIL: i32 = 76;
pub const FOOT: i32 = 72;
pub const WORKSPACES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Files,
    Notes,
    Terminal,
    Calculator,
    Activity,
    Settings,
    Security,
    Devices,
    Browser,
    Games,
    Program(Slot),
}

const APP_COUNT: usize = 10 + TASK_LIMIT;
const _: () = assert!(APP_COUNT <= u16::BITS as usize);

impl App {
    pub const ALL: [App; APP_COUNT] = [
        Self::Files,
        Self::Notes,
        Self::Terminal,
        Self::Calculator,
        Self::Activity,
        Self::Settings,
        Self::Security,
        Self::Devices,
        Self::Browser,
        Self::Games,
        Self::Program(Slot::ALL[0]),
        Self::Program(Slot::ALL[1]),
        Self::Program(Slot::ALL[2]),
    ];

    fn index(self) -> usize {
        match self {
            Self::Files => 0,
            Self::Notes => 1,
            Self::Terminal => 2,
            Self::Calculator => 3,
            Self::Activity => 4,
            Self::Settings => 5,
            Self::Security => 6,
            Self::Devices => 7,
            Self::Browser => 8,
            Self::Games => 9,
            Self::Program(slot) => 10 + slot.index(),
        }
    }

    pub fn name(self) -> &'static str {
        [
            "Files",
            "Notes",
            "Terminal",
            "Calculator",
            "Activity",
            "Settings",
            "Security",
            "Devices",
            "Browser",
            "Games",
            "Program",
        ][self.index().min(10)]
    }

    pub fn icon(self) -> Symbol {
        [
            Symbol::Folder,
            Symbol::Notes,
            Symbol::Terminal,
            Symbol::Calculator,
            Symbol::Activity,
            Symbol::Settings,
            Symbol::Shield,
            Symbol::Display,
            Symbol::Browser,
            Symbol::Gamepad,
            Symbol::Apps,
        ][self.index().min(10)]
    }

    fn preferred(self) -> (i32, i32) {
        match self {
            Self::Files => (860, 578),
            Self::Notes => (754, 498),
            Self::Terminal => (720, 436),
            Self::Calculator => (344, 466),
            Self::Activity => (674, 464),
            Self::Settings => (710, 540),
            Self::Security => (678, 494),
            Self::Devices => (690, 520),
            Self::Browser => (884, 600),
            Self::Games => (694, 472),
            Self::Program(_) => (480, 300),
        }
    }

    pub fn minimum(self) -> (i32, i32) {
        match self {
            Self::Files => (580, 455),
            Self::Notes => (505, 326),
            Self::Terminal => (470, 300),
            Self::Calculator => (328, 420),
            Self::Activity => (560, 432),
            Self::Settings => (560, 470),
            Self::Security => (576, 448),
            Self::Devices => (572, 460),
            Self::Browser => (530, 400),
            Self::Games => (596, 450),
            Self::Program(_) => (320, 210),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Floating,
    Left,
    Right,
    Maximized,
}

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub bounds: Rect,
    restored: Rect,
    pub placement: Placement,
    pub workspace: u8,
    pub open: bool,
    pub minimized: bool,
}

impl Window {
    fn new(app: App, screen: Rect) -> Self {
        let (w, h) = app.preferred();
        let area = work_area(screen);
        let x = area.x
            + (area.w - w) / 2
            + match app {
                App::Files => -area.w / 12,
                App::Notes => 44,
                App::Calculator => area.w / 4,
                App::Terminal => -4,
                _ => 0,
            };
        let y = area.y
            + (area.h - h) / 2
            + match app {
                App::Files => -14,
                App::Notes => 20,
                App::Terminal => 36,
                _ => 0,
            };
        let rect = Rect::new(
            x.clamp(area.x, area.right() - w),
            y.clamp(area.y, area.bottom() - h),
            w,
            h,
        );
        Self {
            bounds: rect,
            restored: rect,
            placement: Placement::Floating,
            workspace: 0,
            open: false,
            minimized: false,
        }
    }

    pub fn visible(self, space: u8) -> bool {
        self.open && !self.minimized && self.workspace == space
    }
}

pub fn work_area(screen: Rect) -> Rect {
    Rect::new(RAIL + 12, 12, screen.w - RAIL - 24, screen.h - FOOT - 12)
}

#[derive(Clone, Copy)]
enum Drag {
    Move {
        app: App,
        offset: Point,
        start: Point,
    },
    Resize {
        app: App,
        start: Point,
        original: Rect,
    },
}

#[derive(Clone, Copy)]
pub struct Windows {
    screen: Rect,
    pub workspace: u8,
    entries: [Window; APP_COUNT],
    order: [App; APP_COUNT],
    drag: Option<Drag>,
    hidden: [u16; WORKSPACES as usize],
}

impl Windows {
    pub fn new(screen: Rect) -> Self {
        Self {
            screen,
            workspace: 0,
            entries: App::ALL.map(|app| Window::new(app, screen)),
            order: App::ALL,
            drag: None,
            hidden: [0; WORKSPACES as usize],
        }
    }

    pub fn window(&self, app: App) -> Window {
        self.entries[app.index()]
    }

    pub fn visible(&self) -> impl DoubleEndedIterator<Item = App> + '_ {
        self.order
            .iter()
            .copied()
            .filter(|&app| self.window(app).visible(self.workspace))
    }

    pub fn active(&self) -> Option<App> {
        self.visible().next_back()
    }

    pub(super) fn show_program(&mut self, slot: Slot, width: i32, height: i32) {
        let area = work_area(self.screen);
        let width = width.clamp(320, area.w);
        let height = height.clamp(210, area.h);
        let app = App::Program(slot);
        let shift = match slot.index() {
            1 => 38,
            2 => -38,
            _ => 0,
        };
        let x = ((area.w - width) / 2 + shift).clamp(0, area.w - width);
        let y = ((area.h - height) / 2 + shift).clamp(0, area.h - height);
        let rect = area.at(x, y, width, height);
        let win = &mut self.entries[app.index()];
        win.bounds = rect;
        win.restored = rect;
        win.placement = Placement::Floating;
        self.show(app);
    }

    pub fn show(&mut self, app: App) {
        let w = &mut self.entries[app.index()];
        w.open = true;
        w.minimized = false;
        w.workspace = self.workspace;
        if let Some(idx) = self.order.iter().position(|&a| a == app) {
            self.order[idx..].rotate_left(1);
        }
    }

    pub fn close(&mut self, app: App) {
        self.entries[app.index()].open = false;
        self.drag = None;
    }

    pub fn minimize(&mut self, app: App) {
        self.entries[app.index()].minimized = true;
        self.drag = None;
    }

    pub fn cycle(&mut self) {
        if let Some(app) = self.active() {
            let idx = self.order.iter().position(|&a| a == app).unwrap();
            self.order[..=idx].rotate_right(1);
        }
    }

    pub fn toggle_desktop(&mut self) {
        let hide = self.active().is_some();
        let mask = &mut self.hidden[self.workspace as usize];
        if hide {
            *mask = 0;
        }
        for (i, w) in self.entries.iter_mut().enumerate() {
            if w.open && w.workspace == self.workspace {
                if hide && !w.minimized {
                    *mask |= 1 << i;
                    w.minimized = true;
                } else if !hide && *mask & (1 << i) != 0 {
                    w.minimized = false;
                }
            }
        }
        if !hide {
            *mask = 0;
        }
        self.drag = None;
    }

    pub fn switch(&mut self, n: u8) {
        if n < WORKSPACES {
            self.workspace = n;
            self.drag = None;
        }
    }

    pub fn resize_screen(&mut self, screen: Rect) {
        self.screen = screen;
        self.drag = None;
        let area = work_area(screen);
        for app in App::ALL {
            let win = &mut self.entries[app.index()];
            let mut r = win.restored;
            r.w = r.w.min(area.w);
            r.h = r.h.min(area.h);
            r.x = r.x.clamp(area.x, area.right() - r.w);
            r.y = r.y.clamp(area.y, area.bottom() - r.h);
            let mode = win.placement;
            win.restored = r;
            win.bounds = r;
            self.place(app, mode);
        }
    }

    pub fn place(&mut self, app: App, placement: Placement) {
        let area = work_area(self.screen);
        let w = &mut self.entries[app.index()];
        if w.placement == Placement::Floating {
            w.restored = w.bounds;
        }
        let (minimum, _) = app.minimum();
        let width = ((area.w - 10) / 2).max(minimum);
        w.bounds = match placement {
            Placement::Floating => w.restored,
            Placement::Maximized => area,
            Placement::Left => Rect::new(area.x, area.y, width, area.h),
            Placement::Right => Rect::new(area.right() - width, area.y, width, area.h),
        };
        w.placement = placement;
    }

    pub fn maximize(&mut self, app: App) {
        let mode = if self.window(app).placement == Placement::Maximized {
            Placement::Floating
        } else {
            Placement::Maximized
        };
        self.place(app, mode);
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn begin(&mut self, app: App, p: Point, resize: bool) {
        let win = self.window(app);
        if resize && win.placement == Placement::Floating {
            self.drag = Some(Drag::Resize {
                app,
                start: p,
                original: win.bounds,
            });
        } else if !resize {
            let offset = Point::new(
                (p.x - win.bounds.x) * win.restored.w / win.bounds.w,
                p.y - win.bounds.y,
            );
            self.drag = Some(Drag::Move {
                app,
                offset,
                start: p,
            });
        }
    }

    pub fn motion(&mut self, p: Point) -> Rect {
        let area = work_area(self.screen);
        let Some(drag) = self.drag else {
            return Rect::default();
        };
        let app = match drag {
            Drag::Move { app, .. } | Drag::Resize { app, .. } => app,
        };
        let old = self.window(app).bounds;
        let new = match drag {
            Drag::Move { offset, start, .. } => {
                if p == start {
                    return Rect::default();
                }
                let mut r = if self.window(app).placement == Placement::Floating {
                    old
                } else {
                    self.window(app).restored
                };
                r.x = (p.x - offset.x).clamp(RAIL, self.screen.w - r.w);
                r.y = (p.y - offset.y).clamp(0, area.bottom() - r.h);
                r
            }
            Drag::Resize {
                start, original, ..
            } => {
                let (min_w, min_h) = app.minimum();
                let w = (original.w + p.x - start.x).clamp(min_w, self.screen.w - original.x);
                let h = (original.h + p.y - start.y).clamp(min_h, area.bottom() - original.y);
                Rect::new(original.x, original.y, w, h)
            }
        };
        let win = &mut self.entries[app.index()];
        win.bounds = new;
        win.restored = new;
        win.placement = Placement::Floating;
        old.union(new).inset(-36)
    }

    pub fn end(&mut self, p: Point) {
        if let Some(Drag::Move { app, start, .. }) = self.drag.take() {
            if p == start {
                return;
            }
            if p.y <= 4 {
                self.place(app, Placement::Maximized);
            } else if p.x <= RAIL + 4 {
                self.place(app, Placement::Left);
            } else if p.x >= self.screen.w - 4 {
                self.place(app, Placement::Right);
            }
        }
    }
}

#[cfg(test)]
mod tests;
