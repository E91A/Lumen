use super::{
    files::Item,
    view::{Action, View},
    App, Context, Desktop,
};
use crate::{
    fixed::Text,
    ui::{Font, Point, Rect, Symbol},
};

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub enum Overlay {
    #[default]
    None,
    Search,
    Quick,
    Power,
    Delete(usize),
    Preview(Item),
    FileMenu(Item, Point),
    Game(super::games::Client, bool),
    Run(Item, bool),
    Remove(usize, bool),
}

impl Desktop {
    pub(super) fn overlay(&self, v: &mut View<'_, '_>, ctx: &Context<'_>) {
        let t = v.theme;
        if let Some((slot, dialog)) = ctx.modal() {
            v.bind(self.screen, Action::Focus);
            let area = self.dialog_box(v, dialog.title.as_str(), dialog.message.as_str());
            let origin = area.at(20, area.h - 56, 24, 34);
            if !v.c.program_icon(origin, ctx.task(slot).icon) {
                v.c.symbol(Symbol::Apps, origin, 16, t.body);
            }
            v.c.truncate(
                area.at(50, area.h - 56, area.w - 180, 34),
                ctx.task(slot).name,
                Font::SmallBold,
                t.muted,
            );
            v.button(
                area.at(area.w - 110, area.h - 56, 86, 34),
                "OK",
                Action::Accept,
                true,
            );
            return;
        }
        if self.overlay == Overlay::None {
            return;
        }
        v.bind(self.screen, Action::Dismiss);
        match self.overlay {
            Overlay::Preview(item) => self.preview(v, ctx, item),
            Overlay::FileMenu(item, origin) => self.file_menu(v, item, origin),
            Overlay::Game(client, focus) => {
                let title = crate::text!(80, "Exit to {}?", client.name());
                let body="Lumen will save your profile and shut down. Windows will ask before opening the client. Unsaved program data will be lost.";
                let area = self.dialog_box(v, title.as_str(), body);
                v.button(
                    area.at(area.w - 264, area.h - 56, 92, 34),
                    "Cancel",
                    Action::Dismiss,
                    !focus,
                );
                v.button(
                    area.at(area.w - 160, area.h - 56, 136, 34),
                    "Save and exit",
                    Action::ConfirmGame,
                    focus,
                );
            }
            Overlay::Remove(slot, focus) => {
                let name = Item::Saved(slot).name(&self.profile, ctx);
                let title = crate::text!(96, "Remove {}?", name.as_str());
                let area = self.dialog_box(
                    v,
                    title.as_str(),
                    "This removes the copy in Programs. Your original file stays on its drive.",
                );
                v.button(
                    area.at(area.w - 240, area.h - 56, 94, 34),
                    "Cancel",
                    Action::Dismiss,
                    !focus,
                );
                v.button(
                    area.at(area.w - 132, area.h - 56, 108, 34),
                    "Remove",
                    Action::ConfirmRemove,
                    focus,
                );
            }
            Overlay::Run(item, focus) => {
                let name = item.name(&self.profile, ctx);
                let title = crate::text!(96, "Run {}?", name.as_str());
                let mut body=crate::fixed::Text::<768>::from_str_lossy("Only run programs you trust. This app gets private memory and temporary files. It cannot access your notes, drives or network.");
                if matches!(item, Item::Stored(_, _) | Item::Saved(_)) {
                    use core::fmt::Write as _;
                    if !ctx.media.dependencies.is_empty() {
                        let _ = write!(body, "\n\nAlso runs   {}", ctx.media.dependencies);
                    }
                    if !ctx.media.arguments.is_empty() {
                        let _ = write!(body, "\n\nArguments   {}", ctx.media.arguments);
                    }
                }
                let area = self.dialog_box(v, title.as_str(), body.as_str());
                let cancel = area.at(area.w - 240, area.h - 56, 94, 34);
                let run = area.at(area.w - 132, area.h - 56, 108, 34);
                if self.can_store(item, ctx) {
                    v.button(
                        area.at(24, area.h - 56, 159, 34),
                        "Save to Programs",
                        Action::SaveProgram,
                        false,
                    );
                }
                v.button(cancel, "Cancel", Action::Dismiss, !focus);
                v.button(run, "Run once", Action::ApprovedRun, focus);
            }
            Overlay::Search => self.draw_search(v, ctx),
            Overlay::Quick => {
                let r = self
                    .screen
                    .at(self.screen.w - 304, self.screen.h - 390, 290, 316);
                v.c.shadow(r, 11);
                v.c.border(r, 11, t.line, t.surface);
                v.bind(r, Action::Focus);
                v.c.text(r.x + 23, r.y + 19, "Quick settings", Font::Heading, t.ink);
                for (i, (s, label, action)) in [
                    (
                        Symbol::Moon,
                        if t.dark {
                            "Switch to light"
                        } else {
                            "Switch to dark"
                        },
                        Action::Theme,
                    ),
                    (
                        Symbol::Keyboard,
                        if self.profile.preferences.french {
                            "French keyboard"
                        } else {
                            "US keyboard"
                        },
                        Action::Keyboard,
                    ),
                    (Symbol::Shield, "Security", Action::Show(App::Security)),
                    (Symbol::Gamepad, "Games", Action::Show(App::Games)),
                    (Symbol::Tune, "All settings", Action::Show(App::Settings)),
                    (Symbol::Power, "Shut down", Action::Power),
                ]
                .into_iter()
                .enumerate()
                {
                    let row = r.at(10, 51 + i as i32 * 42, r.w - 20, 40);
                    if v.bind(row, action) {
                        v.c.round(row, 9, t.control);
                    }
                    v.c.symbol(s, row.at(4, 0, 38, 40), 18, t.body);
                    v.c.text(row.x + 49, row.y + 10, label, Font::Text, t.ink);
                }
            }
            Overlay::Power | Overlay::Delete(_) => {
                let power = self.overlay == Overlay::Power;
                let note;
                let (title, body, label, action) = if power {
                    (
                        "Shut down Lumen?",
                        if ctx.stats.live {
                            "This live session will lose its notes and settings."
                        } else {
                            "Your notes and preferences will be saved first."
                        },
                        "Shut down",
                        Action::Shutdown,
                    )
                } else {
                    let Overlay::Delete(id) = self.overlay else {
                        unreachable!()
                    };
                    let name = Item::Note(id).name(&self.profile, ctx);
                    note =
                        crate::text!(144, "“{}” will be removed from this device.", name.as_str());
                    (
                        "Delete this note?",
                        note.as_str(),
                        "Delete",
                        Action::ConfirmDelete,
                    )
                };
                let area = self.dialog_box(v, title, body);
                if power && ctx.stats.encrypted {
                    v.button(
                        area.at(22, area.h - 56, 90, 34),
                        "Lock",
                        Action::Lock,
                        false,
                    );
                }
                v.button(
                    area.at(area.w - 240, area.h - 56, 94, 34),
                    "Cancel",
                    Action::Dismiss,
                    false,
                );
                v.button(
                    area.at(area.w - 132, area.h - 56, 108, 34),
                    label,
                    action,
                    true,
                );
            }
            Overlay::None => (),
        }
    }

    fn dialog_box(&self, v: &mut View<'_, '_>, title: &str, body: &str) -> Rect {
        use super::editor::lines::Lines;
        let t = v.theme;
        let count = Lines::new(body, 400, Font::Text).count().min(12) as i32;
        let height = 154 + count * 23;
        let r = self.screen.at(
            (self.screen.w - 448) / 2,
            (self.screen.h - height) / 2,
            448,
            height,
        );
        v.c.tint(self.screen, 0x040405, 96);
        v.c.shadow(r, 11);
        v.c.border(r, 11, t.line, t.surface);
        v.bind(r, Action::Focus);
        v.c.truncate(r.at(24, 18, r.w - 48, 36), title, Font::Title, t.ink);
        for (i, line) in Lines::new(body, 400, Font::Text).take(12).enumerate() {
            v.c.text(
                r.x + 24,
                r.y + 65 + i as i32 * 23,
                line.text,
                Font::Text,
                t.body,
            );
        }
        r
    }

    pub(super) fn open_item(&mut self, item: Item, ctx: &Context<'_>) {
        match item {
            Item::Note(id) => {
                self.editor.open(id, &self.profile, false);
                self.windows.show(App::Notes);
            }
            Item::Wallpaper(i) => {
                if self.profile.preferences.wallpaper == i as u8 {
                    return;
                }
                self.change_wall(i as u8, ctx.ticks);
                self.notify("Wallpaper applied", ctx.ticks);
            }
            Item::Saved(id) => {
                self.pending = Some(super::Command::Library(super::LibraryAction::Open(id)));
            }
            Item::Stored(id, _) => {
                self.pending = Some(super::Command::Media(
                    crate::storage::explorer::Request::Open(id),
                ));
            }
            Item::Executable(id) => self.launch(id, Text::from_str_lossy(ctx.apps[id].name), ctx),
        }
    }
}
