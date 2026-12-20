use super::{chrome, Action, App, Command, Context, Desktop, Overlay};
use crate::fixed::Text;

impl Desktop {
    pub(super) fn can_store(&self, item: super::files::Item, ctx: &Context<'_>) -> bool {
        let super::files::Item::Stored(id, crate::storage::files::Kind::Executable) = item else {
            return false;
        };
        let Some(file) = ctx.media.entries().get(id) else {
            return false;
        };
        let name = file.name.as_str();
        ctx.stats.encrypted
            && ctx.stats.writable
            && matches!(ctx.media.program(id), Some(Ok(_)))
            && !self.profile.programs.contains(name)
            && !ctx
                .apps
                .iter()
                .any(|app| app.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn perform(&mut self, action: Action, owner: Option<App>, ctx: &Context<'_>) {
        let now = ctx.ticks;
        let stack = self.windows;
        let previous = self.overlay;
        if !matches!(action, Action::Web(_))
            && !(owner == Some(App::Browser) && action == Action::Focus)
            && self.reader.dismiss_controls()
        {
            self.invalidate(App::Browser);
        }
        if let Some(app) = owner {
            self.windows.show(app);
        }
        let active = self.active();
        match action {
            Action::Focus => (),
            Action::Desktop => self.windows.toggle_desktop(),
            Action::Dismiss => self.dismiss(),
            Action::Move | Action::Resize => {
                if let Some(app) = owner {
                    let double = self.last_click.is_some_and(|(a, t, p)| {
                        a == app
                            && now.saturating_sub(t) < 35
                            && (p.x - self.pointer.x).abs() < 6
                            && (p.y - self.pointer.y).abs() < 6
                    });
                    if action == Action::Move && double {
                        self.windows.maximize(app);
                        self.last_click = None;
                    } else {
                        self.windows
                            .begin(app, self.pointer, action == Action::Resize);
                        self.last_click = Some((app, now, self.pointer));
                    }
                }
            }
            Action::Minimize => {
                if let Some(app) = active {
                    self.windows.minimize(app);
                }
            }
            Action::Maximize => {
                if let Some(app) = active {
                    self.windows.maximize(app);
                }
            }
            Action::Close => {
                if let Some(app) = active {
                    self.close(app, ctx);
                }
            }
            Action::Show(app) => {
                self.overlay = Overlay::None;
                self.windows.show(app);
            }
            Action::Toggle(app) => {
                if active == Some(app) {
                    self.windows.minimize(app);
                } else {
                    self.windows.show(app);
                }
            }
            Action::Workspace(n) => self.windows.switch(n),
            Action::Launcher | Action::Find => self.search(),
            Action::Quick => self.overlay = Overlay::Quick,
            Action::Power => self.overlay = Overlay::Power,
            Action::Lock => {
                self.dismiss();
                self.pending = Some(Command::Lock);
            }
            Action::Shutdown => self.pending = Some(Command::Shutdown),
            Action::Web(input) => {
                let area = chrome::content(self.windows.window(App::Browser).bounds);
                if input == super::browser::Web::Page {
                    self.reader.click_page(ctx.web_frame, area, self.pointer);
                } else {
                    self.reader.act(input, area);
                }
            }
            Action::AppAudio => self.pending = Some(Command::AppAudio),
            Action::Sound => self.pending = Some(Command::Sound),
            Action::Resolution(mode) => self.pending = Some(Command::Resolution(mode)),
            Action::Verify => self.pending = Some(Command::Verify),
            Action::Game(client) => {
                self.client = client;
                if ctx.busy() {
                    self.notify("Close running Windows apps first.", now);
                } else if ctx.stats.game_clients.has(client) {
                    self.overlay = Overlay::Game(client, false);
                } else {
                    self.notify("This Windows launcher is unavailable.", now);
                }
            }
            Action::ConfirmGame => {
                if let Overlay::Game(client, _) = self.overlay {
                    self.dismiss();
                    if !ctx.busy() && ctx.stats.game_clients.has(client) {
                        self.pending = Some(Command::Games(client));
                    }
                }
            }
            Action::RemoveProgram(id) => {
                if self.profile.programs.get(id).is_some() && ctx.stats.encrypted {
                    self.overlay = Overlay::Remove(id, false);
                }
            }
            Action::ConfirmRemove => {
                if let Overlay::Remove(id, _) = self.overlay {
                    self.dismiss();
                    self.pending = Some(Command::Library(super::LibraryAction::Remove(id)));
                }
            }
            Action::SaveProgram => {
                use super::files::Item;
                if let Overlay::Run(item, _) | Overlay::Preview(item) = self.overlay {
                    if let Item::Stored(id, _) = item {
                        if self.can_store(item, ctx) {
                            self.dismiss();
                            self.pending = Some(Command::Library(super::LibraryAction::Store(id)));
                        }
                    }
                }
            }
            Action::ApprovedRun => {
                if let Overlay::Run(item, _) = self.overlay {
                    use super::files::Item;
                    let command = core::mem::take(&mut self.proposed);
                    self.overlay = Overlay::None;
                    let info = match item {
                        Item::Executable(id) => ctx.details.get(id).copied(),
                        Item::Stored(id, _) => ctx.media.program(id),
                        Item::Saved(id) => ctx.media.installed(id),
                        _ => None,
                    };
                    if let Some(Ok(program)) = info {
                        if !self.admission(ctx, program.graphical) {
                            self.refresh();
                            return;
                        }
                        self.pending = match item {
                            Item::Executable(id)
                                if ctx.apps.get(id).is_some_and(|app| app.external()) =>
                            {
                                Some(Command::Run(id, command))
                            }
                            Item::Saved(slot)
                                if matches!(ctx.media.installed(slot), Some(Ok(_))) =>
                            {
                                Some(Command::Library(super::LibraryAction::Run(slot)))
                            }
                            Item::Stored(id, crate::storage::files::Kind::Executable)
                                if matches!(ctx.media.program(id), Some(Ok(_))) =>
                            {
                                Some(Command::RunFile(id))
                            }
                            _ => None,
                        };
                        if self.pending.is_some() && !program.graphical {
                            self.windows.show(App::Terminal);
                        }
                    }
                }
            }
            Action::Theme => {
                self.profile.preferences.dark ^= true;
                self.changed(now);
            }
            Action::Keyboard => {
                self.profile.preferences.french ^= true;
                self.changed(now);
            }
            Action::WebLanguage => {
                self.profile.preferences.web_french ^= true;
                self.changed(now);
            }
            Action::Layout => {
                self.profile.preferences.list_view ^= true;
                self.files.refresh();
                self.changed(now);
            }
            Action::Wallpaper(i) => self.change_wall(i, now),
            Action::Browse(input) => self.browse(input, ctx),
            Action::File(item) => {
                self.overlay = Overlay::None;
                self.open_item(item, ctx);
            }
            Action::New => self.new_note(now),
            Action::Save => self.save_at = Some(now),
            Action::EditTitle => self.editor.edit_title(&self.profile),
            Action::EditBody => {
                let area = chrome::content(self.windows.window(App::Notes).bounds);
                self.editor.click(area, &self.profile, self.pointer);
            }
            Action::Delete => self.overlay = Overlay::Delete(self.editor.id),
            Action::ConfirmDelete => {
                if let Overlay::Delete(id) = self.overlay {
                    if self.profile.remove(id) {
                        if self.editor.id == id {
                            self.editor.open(id, &self.profile, false);
                        } else if self.editor.id > id {
                            self.editor.id -= 1;
                        }
                        self.files.refresh();
                        self.changed(now);
                    }
                }
                self.overlay = Overlay::None;
            }
            Action::Calc(ch) => self.calc.press(ch),
            Action::ProgramClick(i) => {
                if let Some(App::Program(slot)) = owner {
                    if let Some(input) = self.program_click(ctx, slot, i) {
                        self.pending = Some(Command::Program(slot, input));
                    }
                }
            }
            Action::Stop(slot) => self.pending = Some(Command::Stop(slot)),
            Action::Accept => self.pending = Some(Command::Answer(Text::new())),
            Action::Select(index) => {
                if let Some(result) = self.result(index, ctx) {
                    self.overlay = Overlay::None;
                    self.perform(result, None, ctx);
                }
            }
            Action::Tile(mode) => {
                if let Some(app) = active {
                    self.windows.place(app, mode);
                }
            }
        }
        self.action_changed(action, &stack, previous);
    }
}
