use super::{
    browser::Web, chrome, files::Browse, windows::Placement, Action, App, Command, Context,
    Desktop, Overlay,
};
use crate::{
    compat::broker::window::Input,
    fixed::Text,
    input::{Key, Stroke},
};

impl Desktop {
    pub fn keystroke(&mut self, s: Stroke, ctx: &Context<'_>) {
        let key = s.key;
        if s.ctrl && s.alt && matches!(key, Key::Char('l' | 'L')) && ctx.stats.encrypted {
            self.dismiss();
            self.pending = Some(Command::Lock);
            return;
        }
        if ctx.modal().is_some() {
            if matches!(key, Key::Enter | Key::Escape | Key::Char(' ')) {
                self.pending = Some(Command::Answer(Text::new()));
            }
            return;
        }
        if self.overlay != Overlay::None {
            self.menu_key(s, ctx);
            return;
        }
        if self.active() == Some(App::Browser) {
            let area = chrome::content(self.windows.window(App::Browser).bounds);
            if let Some(changed) = self.reader.page_key(s, ctx.web_frame, area) {
                self.damage.add(changed);
                return;
            }
        }
        let shortcut = match (key, s.ctrl, s.alt) {
            (Key::Escape, true, false) if s.shift => Some(Action::Show(App::Activity)),
            (Key::Super, _, _) | (Key::Char(' '), true, _) => Some(Action::Find),
            (Key::Char('e'), true, _) => Some(Action::Show(App::Files)),
            (Key::Char('t'), true, _) => Some(Action::Show(App::Terminal)),
            (Key::Char('d'), true, false) if self.active() == Some(App::Files) => {
                Some(Action::Browse(Browse::Folder(super::files::Folder::Drives)))
            }
            (Key::Char('g'), true, false) => Some(Action::Show(App::Games)),
            (Key::Char('b'), true, _) => Some(Action::Show(App::Browser)),
            (Key::Char('l' | 'a'), true, false) if self.active() == Some(App::Browser) => {
                Some(Action::Web(Web::Address))
            }
            (Key::Left, _, true) if self.active() == Some(App::Browser) => {
                Some(Action::Web(Web::Back))
            }
            (Key::Right, _, true) if self.active() == Some(App::Browser) => {
                Some(Action::Web(Web::Next))
            }
            (Key::Char('n'), true, _) => Some(Action::New),
            (Key::Char('s'), true, _) => Some(Action::Save),
            (Key::Char('i' | 'I'), true, false) if self.active() == Some(App::Files) => {
                if let Some(id) = self.files.selected_file() {
                    Some(Action::Browse(Browse::Check(id)))
                } else {
                    self.notify("Select a file on a drive to scan it.", ctx.ticks);
                    return;
                }
            }
            (Key::Char('f'), true, _) if self.active() == Some(App::Files) => {
                Some(Action::Browse(Browse::Search))
            }
            (Key::Char('f'), true, _) => Some(Action::Find),
            (Key::Char('d'), true, _) => Some(Action::Desktop),
            (Key::Char('c'), true, _)
                if self.active() == Some(App::Terminal) && ctx.console().state.active() =>
            {
                ctx.terminal.map(Action::Stop)
            }
            (Key::Char('1'..='3'), true, _) => {
                let Key::Char(c) = key else { unreachable!() };
                Some(Action::Workspace(c as u8 - b'1'))
            }
            (Key::Left, true, _) => Some(Action::Tile(Placement::Left)),
            (Key::Right, true, _) => Some(Action::Tile(Placement::Right)),
            (Key::Up, true, _) => Some(Action::Maximize),
            (Key::Down, true, _) => Some(Action::Minimize),
            (Key::Function(4), _, true) => Some(Action::Close),
            (Key::Function(1), _, _) => Some(Action::Show(App::Settings)),
            (Key::Function(2), _, _) if self.active() == Some(App::Files) => self
                .files
                .selected_note()
                .map(|id| Action::Browse(Browse::Rename(id))),
            (Key::Delete, false, false) if self.active() == Some(App::Files) => self
                .files
                .selected_program()
                .map(Action::RemoveProgram)
                .or_else(|| {
                    self.files
                        .selected_note()
                        .map(|id| Action::Browse(Browse::Delete(id)))
                }),
            (Key::Function(2), _, _) => Some(Action::Show(App::Terminal)),
            (Key::Function(3), _, _) => Some(Action::Show(App::Files)),
            (Key::Tab, _, true) => {
                self.windows.cycle();
                self.refresh();
                return;
            }
            _ => None,
        };
        if let Some(a) = shortcut {
            self.perform(a, None, ctx);
            return;
        }
        if s.ctrl && !s.alt && matches!(key, Key::Char('a' | 'A')) {
            if let Some(App::Program(slot)) = self.active() {
                self.pending = Some(Command::Program(slot, Input::SelectAll));
                return;
            }
        }
        if s.ctrl || s.alt {
            return;
        }
        let Some(active) = self.active() else {
            if let Key::Char(c) = key {
                if c.is_whitespace() {
                    return;
                }
                self.search();
                self.search.query.push(c);
            }
            return;
        };
        match active {
            App::Program(slot) => {
                let input = match key {
                    Key::Char(c) => Input::Character(c),
                    Key::Enter => Input::Character('\r'),
                    Key::Backspace => Input::Character('\x08'),
                    Key::Escape => Input::Character('\x1b'),
                    Key::Left
                    | Key::Right
                    | Key::Home
                    | Key::End
                    | Key::Up
                    | Key::Down
                    | Key::Delete
                    | Key::Tab => Input::Key(key, s.shift),
                    _ => return,
                };
                self.pending = Some(Command::Program(slot, input));
                return;
            }
            App::Terminal if matches!(key, Key::PageUp | Key::PageDown) => {
                let area = chrome::content(self.windows.window(active).bounds);
                let lines = ((area.h - 56) / 21 - 1).max(1);
                self.terminal
                    .scroll(if key == Key::PageUp { -lines } else { lines }, area, ctx);
                self.invalidate(App::Terminal);
            }
            App::Terminal => {
                let area = chrome::content(self.windows.window(active).bounds);
                let before = if key == Key::Enter {
                    None
                } else {
                    self.terminal.prompt(area, ctx)
                };
                match self.terminal.key(key, ctx, &self.profile) {
                    Some(Command::Open(app)) => {
                        self.windows.show(app);
                        self.refresh();
                    }
                    Some(Command::CloseTerminal) => self.close(active, ctx),
                    Some(Command::Run(id, cmd)) => self.launch(id, cmd, ctx),
                    Some(cmd) => self.pending = Some(cmd),
                    None => {
                        if let Some(change) =
                            before.and_then(|old| old.change(self.terminal.prompt(area, ctx)?))
                        {
                            self.damage.add(change);
                            return;
                        }
                    }
                }
            }
            App::Notes => {
                let area = chrome::content(self.windows.window(active).bounds);
                if self
                    .editor
                    .update(&mut self.profile, key, area, &mut self.damage)
                {
                    if ctx.stats.writable && !self.save_pending() {
                        self.damage.add(self.editor.status_area(area));
                    }
                    self.changed(ctx.ticks);
                    self.invalidate(App::Files);
                }
                return;
            }
            App::Games => match key {
                Key::Tab | Key::Up | Key::Down => self.client = self.client.other(),
                Key::Enter => self.perform(Action::Game(self.client), None, ctx),
                _ => (),
            },
            App::Files => self.files_key(key, ctx),
            App::Browser => {
                let area = chrome::content(self.windows.window(App::Browser).bounds);
                self.damage.add(self.reader.key(key, area));
                return;
            }
            App::Calculator => match key {
                Key::Char(c) => self.calc.press(c),
                Key::Enter => self.calc.press('='),
                Key::Backspace => self.calc.press('←'),
                Key::Escape => self.calc.press('C'),
                _ => (),
            },
            App::Activity | App::Settings | App::Security | App::Devices => return,
        }
        self.invalidate(active);
    }

    fn menu_key(&mut self, s: Stroke, ctx: &Context<'_>) {
        let k = s.key;
        match (self.overlay, k) {
            (_, Key::Escape | Key::Super) => self.dismiss(),
            (Overlay::FileMenu(item, _), Key::Char('i' | 'I')) if s.ctrl => {
                if let Some(id) = item.scan_index() {
                    self.browse(Browse::Check(id), ctx);
                }
            }
            (Overlay::FileMenu(item, _), Key::Char(' ')) => self.browse(Browse::Preview(item), ctx),
            (Overlay::FileMenu(super::files::Item::Note(id), _), Key::Function(2)) => {
                self.browse(Browse::Rename(id), ctx)
            }
            (Overlay::FileMenu(super::files::Item::Note(id), _), Key::Delete) => {
                self.browse(Browse::Delete(id), ctx)
            }
            (Overlay::FileMenu(super::files::Item::Saved(id), _), Key::Delete) => {
                self.perform(Action::RemoveProgram(id), None, ctx)
            }
            (Overlay::Preview(_) | Overlay::Run(_, _), Key::Char('s')) if s.ctrl => {
                self.perform(Action::SaveProgram, None, ctx)
            }
            (Overlay::Remove(id, focus), Key::Tab | Key::Left | Key::Right) => {
                self.overlay = Overlay::Remove(id, !focus)
            }
            (Overlay::Remove(_, true), Key::Enter) => {
                self.perform(Action::ConfirmRemove, None, ctx)
            }
            (Overlay::Remove(_, false), Key::Enter) => self.dismiss(),
            (Overlay::Preview(_), Key::Char(' ')) => self.dismiss(),
            (Overlay::Preview(item), Key::Enter) => {
                self.perform(Self::preview_action(item, ctx), None, ctx)
            }
            (Overlay::FileMenu(item, _), Key::Enter) => self.perform(Action::File(item), None, ctx),
            (Overlay::Preview(_), Key::Up | Key::Down | Key::PageDown | Key::PageUp) => {
                let step = match k {
                    Key::Up => -1,
                    Key::Down => 1,
                    Key::PageUp => -12,
                    _ => 12,
                };
                self.browse(Browse::PreviewScroll(step), ctx);
            }
            (Overlay::Search, Key::Enter) => {
                self.perform(Action::Select(self.search.index), None, ctx)
            }
            (Overlay::Search, Key::Up) => self.search.index = self.search.index.saturating_sub(1),
            (Overlay::Search, Key::Down | Key::Tab) => {
                if self.result(self.search.index + 1, ctx).is_some() {
                    self.search.index += 1;
                }
            }
            (Overlay::Search, Key::Backspace) => {
                self.search.query.pop();
                self.search.index = 0;
            }
            (Overlay::Search, Key::Char(' ')) if s.ctrl => self.dismiss(),
            (Overlay::Search, Key::Char(c)) if !s.ctrl && !s.alt => {
                self.search.query.push(c);
                self.search.index = 0;
            }
            (Overlay::Game(id, focus), Key::Tab | Key::Left | Key::Right) => {
                self.overlay = Overlay::Game(id, !focus)
            }
            (Overlay::Game(_, true), Key::Enter) => self.perform(Action::ConfirmGame, None, ctx),
            (Overlay::Game(_, false), Key::Enter) => self.dismiss(),
            (Overlay::Run(id, focus), Key::Tab | Key::Left | Key::Right) => {
                self.overlay = Overlay::Run(id, !focus)
            }
            (Overlay::Run(_, true), Key::Enter) => self.perform(Action::ApprovedRun, None, ctx),
            (Overlay::Run(_, false), Key::Enter) => self.dismiss(),
            (Overlay::Power, Key::Enter) => self.pending = Some(Command::Shutdown),
            (Overlay::Delete(_), Key::Enter) => self.perform(Action::ConfirmDelete, None, ctx),
            _ => (),
        }
        self.refresh();
    }
}
