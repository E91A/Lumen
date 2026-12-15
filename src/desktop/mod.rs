mod actions;
mod activity;
mod artwork;
pub use artwork::ProgramIcons;
mod browser;
pub use browser::{PageInput, PageSource, Viewport};
mod calculator;
mod chrome;
mod context;
mod damage;
mod date;
mod editor;
mod files;
pub mod games;
mod hardware;
mod keyboard;
mod overlay;
mod pointer;
mod program;
mod search;
mod security;
mod settings;
mod terminal;
#[cfg(test)]
mod tests;
mod view;
mod windows;
mod workspace;

use crate::{
    fixed::Text,
    profile::Profile,
    ui::{Canvas, Damage, Font, Point, Rect, Theme},
};
use calculator::Calculator;
pub use context::{Context, MediaView, Slot, Stats, Task, TASK_LIMIT};
pub use date::Clock;
use editor::Editor;
use files::Browser;
use overlay::Overlay;
use search::Search;
use terminal::Terminal;
pub use view::Regions;
use view::{Action, Hit, View};
pub use windows::App;
use windows::Windows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryAction {
    Preview(usize),
    Open(usize),
    Run(usize),
    Store(usize),
    Remove(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramSource {
    Drive(usize),
    Saved(usize),
}

pub enum Command {
    Prepare(ProgramSource, Text<256>),
    Library(LibraryAction),
    Program(Slot, crate::compat::broker::window::Input),
    Games(games::Client),
    Run(usize, Text<256>),
    Media(crate::storage::explorer::Request),
    RunFile(usize),
    Answer(Text<256>),
    Stop(Slot),
    Shutdown,
    Lock,
    Verify,
    Sound,
    AppAudio,
    Resolution(crate::devices::Resolution),
    Open(App),
    CloseTerminal,
}

pub struct Desktop {
    pub profile: Profile,
    pub pointer: Point,
    screen: Rect,
    windows: Windows,
    files: Browser,
    reader: browser::Browser,
    client: games::Client,
    editor: Editor,
    terminal: Terminal,
    calc: Calculator,
    overlay: Overlay,
    search: Search,
    hover: Option<Hit>,
    left_down: bool,
    right_down: bool,
    damage: Damage,
    pending: Option<Command>,
    proposed: Text<256>,
    save_at: Option<u64>,
    save_failed: bool,
    notice: Text<128>,
    notice_until: u64,
    modal: Option<Slot>,
    program_revision: [Option<(u32, u64)>; TASK_LIMIT],
    last_click: Option<(App, u64, Point)>,
}

impl Desktop {
    pub fn new(screen: Rect, profile: Profile) -> Self {
        Self {
            profile,
            pointer: Point::new(screen.w - 127, screen.h - 145),
            screen,
            windows: Windows::new(screen),
            files: Browser::default(),
            reader: browser::Browser::default(),
            client: games::Client::default(),
            editor: Editor::default(),
            terminal: Terminal::default(),
            calc: Calculator::default(),
            overlay: Overlay::None,
            search: Search::default(),
            hover: None,
            left_down: false,
            right_down: false,
            damage: screen.into(),
            pending: None,
            proposed: Text::new(),
            save_at: None,
            save_failed: false,
            notice: Text::new(),
            notice_until: 0,
            modal: None,
            program_revision: [None; TASK_LIMIT],
            last_click: None,
        }
    }

    pub fn wallpaper_cover(&self, damage: Rect) -> Rect {
        if self.covers(damage) {
            return damage;
        }
        self.active().map_or_else(Rect::default, |app| {
            self.windows.window(app).bounds.inset(11)
        })
    }

    pub fn covers(&self, rect: Rect) -> bool {
        let Some(app) = self.active() else {
            return false;
        };
        let b = self.windows.window(app).bounds;
        rect.intersect(b) == rect
            && ((rect.x >= b.x + 11 && rect.right() <= b.right() - 11)
                || (rect.y >= b.y + 11 && rect.bottom() <= b.bottom() - 11))
    }

    pub fn draw(&self, c: &mut Canvas<'_>, regions: &mut Regions, ctx: &Context<'_>) {
        regions.clear();
        let mut v = View {
            c,
            regions,
            hover: self.hover,
            owner: None,
            theme: Theme::get(self.profile.preferences.dark),
        };
        let top = self.active();

        let clip = v.c.damage();
        let hidden = self.covers(clip);
        if hidden {
            v.c.suspend();
        }
        self.shell(&mut v, ctx);
        for app in self.windows.visible() {
            if hidden && Some(app) == top {
                v.c.resume(clip);
            }
            self.window(&mut v, app, ctx);
        }
        if !self.notice.is_empty() {
            let text = self.notice.as_str();
            let w = (Font::Bold.width(text) + 34).min(self.screen.w - 60);
            let area = Rect::new((self.screen.w - w) / 2, self.screen.h - 56, w, 36);
            v.c.glass(area, 8, 0x232326, 247);
            v.c.truncate(area.at(17, 0, w - 34, 36), text, Font::Bold, 0xffffff);
        }
        self.overlay(&mut v, ctx);
    }

    pub fn resize(&mut self, bounds: Rect) {
        self.screen = bounds;
        self.pointer.x = self.pointer.x.clamp(0, bounds.w - 1);
        self.pointer.y = self.pointer.y.clamp(0, bounds.h - 1);
        self.hover = None;
        self.windows.resize_screen(bounds);
        self.files.refresh();
        self.refresh();
    }

    pub fn presenting_media(&self) -> bool {
        use files::Item;
        matches!(
            self.overlay,
            Overlay::Run(Item::Stored(_, _) | Item::Saved(_), _)
                | Overlay::Preview(Item::Stored(_, _) | Item::Saved(_))
        )
    }

    pub fn command(&mut self) -> Option<Command> {
        self.pending.take()
    }

    pub fn damage(&mut self) -> Damage {
        core::mem::take(&mut self.damage)
    }

    pub fn active(&self) -> Option<App> {
        self.windows.active()
    }

    pub fn workspace(&self) -> u8 {
        self.windows.workspace
    }

    pub fn save_pending(&self) -> bool {
        self.save_at.is_some() || self.save_failed
    }

    pub fn save_due(&self, ticks: u64) -> bool {
        self.save_at.is_some_and(|at| ticks >= at)
    }

    pub fn saved(&mut self, ok: bool, ticks: u64) {
        self.save_at = None;
        self.save_failed = !ok;
        let window = self.windows.window(App::Notes);
        if window.visible(self.windows.workspace) {
            self.damage
                .add(self.editor.status_area(chrome::content(window.bounds)));
        }
        if !ok {
            self.notify(
                "Profile disk unavailable. Changes are in memory only.",
                ticks,
            );
        }
    }

    fn changed(&mut self, now: u64) {
        self.save_at = Some(now + 75);
    }

    fn invalidate(&mut self, app: App) {
        let w = self.windows.window(app);
        if w.visible(self.windows.workspace) {
            self.damage.add(w.bounds);
        }
    }

    fn refresh(&mut self) {
        self.damage = self.screen.into();
    }

    pub fn minute_changed(&mut self) {
        self.damage.add(self.clock_area());
    }

    pub fn tick(&mut self, now: u64) {
        self.invalidate(App::Activity);
        if !self.notice.is_empty() && now >= self.notice_until {
            self.notice.clear();
            self.damage
                .add(self.screen.at(0, self.screen.h - 62, self.screen.w, 50));
        }
    }

    pub fn notify(&mut self, text: &str, now: u64) {
        self.notice = Text::from_str_lossy(text);
        self.notice_until = now + 235;
        self.refresh();
    }

    pub fn process_changed(&mut self, ctx: &Context<'_>, slot: Slot) {
        use crate::compat::State;
        let stack = self.windows;
        let task = ctx.task(slot);
        if ctx.terminal == Some(slot) {
            if matches!(
                task.state,
                State::Fault(_) | State::Unsupported(_) | State::Input(_) | State::Exited(1..)
            ) {
                self.windows.show(App::Terminal);
            }
            if !task.state.active() {
                self.terminal.finish(task);
            }
            self.invalidate(App::Terminal);
        } else if let State::Unsupported(api) = task.state {
            let msg = crate::text!(
                144,
                "{} needs {}. This function is unavailable.",
                task.name,
                api.name()
            );
            self.notify(msg.as_str(), ctx.ticks);
        } else if matches!(task.state, State::Fault(_) | State::Exited(1..)) {
            let msg = crate::text!(
                144,
                "{} stopped unexpectedly. Other apps can keep running.",
                task.name
            );
            self.notify(msg.as_str(), ctx.ticks);
        }
        self.stack_changed(&stack);
        self.invalidate(App::Activity);
        if matches!(task.state, State::Dialog) {
            self.refresh();
        }
    }

    fn admission(&mut self, ctx: &Context<'_>, graphical: bool) -> bool {
        if ctx.can_start(graphical) {
            return true;
        }
        if !graphical && ctx.console().state.active() {
            self.notify("Finish the command in Terminal first.", ctx.ticks);
            self.windows.show(App::Terminal);
        } else {
            self.notify(
                "Close a Windows app to make room. Activity shows running apps.",
                ctx.ticks,
            );
        }
        false
    }

    pub fn load_error(&mut self, message: &str) {
        self.windows.show(App::Terminal);
        self.terminal.print(message);
        self.terminal.print("\n");
        self.refresh();
    }

    fn launch(&mut self, id: usize, command: Text<256>, ctx: &Context<'_>) {
        let was_terminal = self.active() == Some(App::Terminal);
        if let Some(Ok(info)) = ctx.details.get(id) {
            if !self.admission(ctx, info.graphical) {
                return;
            }
        }
        let Some(app) = ctx.apps.get(id) else {
            return;
        };
        if !matches!(ctx.details.get(id), Some(Ok(_))) {
            self.overlay = Overlay::Preview(files::Item::Executable(id));
        } else if app.external() {
            self.proposed = command;
            self.overlay = Overlay::Run(files::Item::Executable(id), false);
        } else {
            if !matches!(ctx.details.get(id),Some(Ok(info)) if info.graphical) {
                self.windows.show(App::Terminal);
            }
            self.pending = Some(Command::Run(id, command));
        }
        if self.overlay == Overlay::None && was_terminal && self.active() == Some(App::Terminal) {
            self.invalidate(App::Terminal);
        } else {
            self.refresh();
        }
    }

    fn change_wall(&mut self, index: u8, now: u64) {
        self.profile.preferences.wallpaper = index;
        self.changed(now);
        self.refresh();
    }

    fn new_note(&mut self, now: u64) {
        if let Some(id) = self.profile.create() {
            self.editor.open(id, &self.profile, true);
            self.windows.show(App::Notes);
            self.changed(now);
        } else {
            self.notify("This notebook is full. Delete a note to make room.", now);
        }
    }

    fn dismiss(&mut self) {
        self.proposed = Text::new();
        self.overlay = Overlay::None;
    }

    fn search(&mut self) {
        self.search = Search::default();
        self.overlay = Overlay::Search;
        self.refresh();
    }

    fn close(&mut self, app: App, ctx: &Context<'_>) {
        if let App::Program(slot) = app {
            if ctx.task(slot).surface.is_some() {
                self.pending = Some(Command::Program(
                    slot,
                    crate::compat::broker::window::Input::Close,
                ));
                return;
            }
        }
        if app == App::Terminal && ctx.console().state.active() && ctx.console().surface.is_none() {
            if let Some(slot) = ctx.terminal {
                self.pending = Some(Command::Stop(slot));
            }
        }
        if app == App::Browser {
            self.reader.disconnect();
        }
        self.windows.close(app);
        self.refresh();
    }
}
