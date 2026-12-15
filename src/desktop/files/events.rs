use super::{draw::capacity, Browser, Column, Context, Folder, Item, Kind};
use crate::{desktop::Command, storage::explorer::Request};
use crate::{
    desktop::{chrome, App, Desktop, Overlay},
    input::Key,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browse {
    Folder(Folder),
    Up,
    Rescan,
    Search,
    Clear,
    Sort(Column),
    Row(Item),
    Preview(Item),
    Check(usize),
    Scroll(i32),
    Page(bool),
    Menu(Item),
    Rename(usize),
    Delete(usize),
    PreviewScroll(i32),
}

impl Browser {
    fn navigate(&mut self, delta: i32, items: &[Item], lines: usize) {
        if items.is_empty() {
            return;
        }
        let index = self
            .selected
            .and_then(|selected| items.iter().position(|&i| i == selected));
        let next = match index {
            Some(i) => i.saturating_add_signed(delta as isize),
            None if delta < 0 => self.offset + lines - 1,
            None => self.offset,
        }
        .min(items.len() - 1);
        self.selected = Some(items[next]);
        self.offset = self.offset.clamp((next + 1).saturating_sub(lines), next);
        self.last_click = None;
    }
}

impl Desktop {
    pub fn saved_program_ready(&mut self, slot: usize, ask: bool) {
        let item = Item::Saved(slot);
        self.overlay = if ask {
            Overlay::Run(item, false)
        } else {
            Overlay::Preview(item)
        };
        self.refresh();
    }

    pub fn library_updated(&mut self, stored: bool, now: u64) {
        self.files.folder = Folder::Programs;
        self.files.clear_filter();
        self.overlay = Overlay::None;
        self.windows.show(App::Files);
        self.saved(true, now);
        self.notify(
            if stored {
                "Encrypted copy saved to Programs"
            } else {
                "Removed from Programs"
            },
            now,
        );
    }

    pub fn media_folder(&mut self) {
        self.files.clear_filter();
        self.overlay = Overlay::None;
        self.refresh();
    }

    pub fn media_ready(&mut self, id: usize, kind: Kind, ask: bool) {
        self.files.preview_offset = 0;
        let item = Item::Stored(id, kind);
        self.overlay = if ask {
            Overlay::Run(item, false)
        } else {
            Overlay::Preview(item)
        };
        self.refresh();
    }

    fn file_capacity(&self) -> usize {
        let area = chrome::content(self.windows.window(App::Files).bounds);
        capacity(area, &self.profile)
    }

    pub(in crate::desktop) fn browse(&mut self, action: Browse, ctx: &Context<'_>) {
        let lines = self.file_capacity();
        let b = &mut self.files;
        b.filtering = false;
        if !matches!(action, Browse::Row(_)) {
            b.last_click = None;
        }
        match action {
            Browse::Folder(folder) => {
                b.folder = folder;
                b.clear_filter();
                if folder == Folder::Drives {
                    self.pending = Some(Command::Media(Request::Scan));
                }
            }
            Browse::Up => self.pending = Some(Command::Media(Request::Up)),
            Browse::Rescan => self.pending = Some(Command::Media(Request::Scan)),
            Browse::Search => b.filtering = true,
            Browse::Clear => b.clear_filter(),
            Browse::Sort(column) => {
                b.descending = b.sort == Some(column) && !b.descending;
                b.sort = Some(column);
                b.refresh();
            }
            Browse::Row(item) => {
                b.selected = Some(item);
                let double = b.last_click.is_some_and(|(previous, now)| {
                    previous == item && ctx.ticks.saturating_sub(now) < 42
                });
                if double {
                    b.last_click = None;
                    if matches!(item, Item::Wallpaper(_)) {
                        b.preview_offset = 0;
                        self.overlay = Overlay::Preview(item);
                    } else {
                        self.open_item(item, ctx);
                    }
                } else {
                    b.last_click = Some((item, ctx.ticks));
                }
            }
            Browse::Check(id) => {
                self.overlay = Overlay::None;
                self.pending = Some(Command::Media(Request::Check(id)));
            }
            Browse::Preview(item) => {
                b.selected = Some(item);
                b.preview_offset = 0;
                if let Item::Saved(slot) = item {
                    self.pending = Some(Command::Library(crate::desktop::LibraryAction::Preview(
                        slot,
                    )));
                } else if let Item::Stored(id, _) = item {
                    self.overlay = Overlay::None;
                    self.pending = Some(Command::Media(Request::Preview(id)));
                } else {
                    self.overlay = Overlay::Preview(item);
                }
            }
            Browse::Menu(item) => {
                b.selected = Some(item);
                self.overlay = Overlay::FileMenu(item, self.pointer);
            }
            Browse::Rename(i) => {
                self.editor.open(i, &self.profile, true);
                self.windows.show(App::Notes);
                self.overlay = Overlay::None;
            }
            Browse::Delete(i) => {
                if self.profile.notes().len() > 1 {
                    self.overlay = Overlay::Delete(i);
                } else {
                    self.overlay = Overlay::None;
                    self.notify("Keep at least one note in the notebook.", ctx.ticks);
                }
            }
            Browse::PreviewScroll(delta) => {
                if let Overlay::Preview(Item::Note(i)) = self.overlay {
                    if let Some(note) = self.profile.notes().get(i) {
                        b.scroll_preview(note.body.as_str(), delta);
                    }
                } else if let Overlay::Preview(Item::Stored(index, Kind::Text | Kind::Html)) =
                    self.overlay
                {
                    if let Some((_, body)) = ctx.media.text.filter(|(id, _)| *id == index) {
                        b.scroll_preview(body, delta);
                    }
                }
            }
            Browse::Scroll(_) | Browse::Page(_) => {
                let total = b.rows(&self.profile, ctx).items().len();
                let step = match action {
                    Browse::Page(next) => {
                        if next {
                            lines as isize
                        } else {
                            -(lines as isize)
                        }
                    }
                    Browse::Scroll(amount) => amount as isize,
                    _ => unreachable!(),
                };
                b.offset = b
                    .offset
                    .min(total.saturating_sub(lines))
                    .saturating_add_signed(step)
                    .min(total.saturating_sub(lines));
                b.selected = None;
            }
        }
    }

    pub(in crate::desktop) fn files_key(&mut self, key: Key, ctx: &Context<'_>) {
        let lines = self.file_capacity();
        let b = &mut self.files;
        let rows = b.rows(&self.profile, ctx);
        let items = rows.items();
        b.offset = rows.first(b.offset, lines);
        match key {
            Key::Escape => b.clear_filter(),
            Key::Up | Key::Down | Key::Home | Key::End | Key::PageDown | Key::PageUp => {
                let delta = match key {
                    Key::Up => -1,
                    Key::Down => 1,
                    Key::PageUp => -(lines as i32),
                    Key::PageDown => lines as i32,
                    Key::Home => -200,
                    Key::End => 200,
                    _ => 0,
                };
                b.filtering = false;
                if b.selected.is_none() && !matches!(key, Key::Up | Key::Down) {
                    b.selected = items.first().copied();
                }
                b.navigate(delta, items, lines);
            }
            Key::Left | Key::Right | Key::Tab if !b.filtering => {
                let active = Folder::ALL.iter().position(|&f| f == b.folder).unwrap_or(0);
                let step = if key == Key::Left {
                    Folder::ALL.len() - 1
                } else {
                    1
                };
                let folder = Folder::ALL[(active + step) % Folder::ALL.len()];
                self.browse(Browse::Folder(folder), ctx);
            }
            Key::Backspace if b.folder == Folder::Drives && b.query.is_empty() && !b.filtering => {
                self.browse(Browse::Up, ctx);
            }
            Key::Function(5) if b.folder == Folder::Drives => self.browse(Browse::Rescan, ctx),
            Key::Backspace => {
                b.query.pop();
                b.refresh();
            }
            Key::Enter => {
                if let Some(item) = b.selected.or_else(|| items.first().copied()) {
                    b.selected = Some(item);
                    b.filtering = false;
                    if matches!(item, Item::Wallpaper(_)) {
                        self.browse(Browse::Preview(item), ctx);
                    } else {
                        self.open_item(item, ctx);
                    }
                    self.refresh();
                }
            }
            Key::Char(' ') if !b.filtering => {
                if let Some(item) = b.selected.or_else(|| items.first().copied()) {
                    self.browse(Browse::Preview(item), ctx);
                    self.refresh();
                }
            }
            Key::Char(ch) => {
                b.filtering = true;
                b.query.push(ch);
                b.refresh();
            }
            _ => (),
        }
    }
}
