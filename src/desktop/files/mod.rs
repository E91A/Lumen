mod draw;
mod events;
mod gallery;
mod menu;
mod preview;
mod rows;
mod scan;

use super::Context;
use crate::storage::files::Kind;
use crate::{
    fixed::Text,
    profile::Profile,
    text,
    ui::{wallpaper, Symbol},
};
pub use events::Browse;
pub use rows::Column;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Folder {
    #[default]
    Home,
    Documents,
    Pictures,
    Programs,
    Drives,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Note(usize),
    Wallpaper(usize),
    Executable(usize),
    Saved(usize),
    Stored(usize, Kind),
}

impl Folder {
    const ALL: [Folder; 5] = [
        Self::Home,
        Self::Documents,
        Self::Pictures,
        Self::Programs,
        Self::Drives,
    ];
    const GROUPS: [Folder; 3] = [Self::Documents, Self::Programs, Self::Pictures];

    fn name(self) -> &'static str {
        match self {
            Self::Home => "All files",
            Self::Documents => "Documents",
            Self::Pictures => "Pictures",
            Self::Programs => "Programs",
            Self::Drives => "Drives",
        }
    }

    pub fn count(self, p: &Profile, ctx: &Context<'_>) -> usize {
        match self {
            Self::Home => Self::GROUPS.iter().map(|f| f.count(p, ctx)).sum(),
            Self::Documents => p.notes().len(),
            Self::Pictures => wallpaper::NAMES.len(),
            Self::Programs => ctx.apps.len() + p.programs.count(),
            Self::Drives => ctx.media.entries().len(),
        }
    }

    pub fn item(self, i: usize, p: &Profile) -> Item {
        match self {
            Self::Documents => Item::Note(i),
            Self::Pictures => Item::Wallpaper(i),
            Self::Programs => match p.programs.entries().nth(i) {
                Some((slot, _)) => Item::Saved(slot),
                None => Item::Executable(i.saturating_sub(p.programs.count())),
            },
            Self::Home | Self::Drives => unreachable!("Real volumes are listed separately"),
        }
    }
}

impl Item {
    pub fn name(self, p: &Profile, ctx: &Context<'_>) -> Text<64> {
        match self {
            Self::Note(i) => {
                let title = p
                    .notes()
                    .get(i)
                    .map(|note| note.title.as_str())
                    .unwrap_or_default();
                if title.is_empty() {
                    Text::from_str_lossy("Untitled.txt")
                } else {
                    text!(64, "{}.txt", title)
                }
            }
            Self::Executable(i) => Text::from_str_lossy(ctx.apps[i].name),
            Self::Saved(i) => p
                .programs
                .get(i)
                .map(|app| Text::from_str_lossy(app.name.as_str()))
                .unwrap_or_default(),
            Self::Stored(i, _) => ctx
                .media
                .entries()
                .get(i)
                .map(|e| Text::from_str_lossy(e.name.as_str()))
                .unwrap_or_default(),
            Self::Wallpaper(i) => Text::from_str_lossy(wallpaper::NAMES[i]),
        }
    }

    pub fn kind(self) -> &'static str {
        match self {
            Self::Note(_) => "Text document",
            Self::Executable(_) => "Windows app",
            Self::Saved(_) => "Saved Windows app",
            Self::Wallpaper(_) => "Wallpaper",
            Self::Stored(_, kind) => kind.description(),
        }
    }

    pub fn icon(self) -> Symbol {
        match self {
            Self::Note(_) => Symbol::Doc,
            Self::Executable(_) | Self::Saved(_) => Symbol::Apps,
            Self::Wallpaper(_) => Symbol::Picture,
            Self::Stored(_, Kind::Volume | Kind::Folder) => Symbol::Folder,
            Self::Stored(_, Kind::Executable) => Symbol::Apps,
            Self::Stored(_, Kind::Html) => Symbol::Browser,
            Self::Stored(_, _) => Symbol::Doc,
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Self::Note(_) => "Open",
            Self::Executable(_) | Self::Saved(_) | Self::Stored(_, Kind::Executable) => "Run",
            Self::Stored(_, Kind::Other) => "Scan",
            Self::Stored(_, _) => "Open",
            Self::Wallpaper(_) => "Set",
        }
    }

    fn bytes(self, p: &Profile, ctx: &Context<'_>) -> usize {
        match self {
            Self::Note(i) => p.notes()[i].body.len(),
            Self::Executable(i) => ctx.apps[i].binary.len(),
            Self::Saved(i) => p.programs.get(i).map(|app| app.bytes).unwrap_or_default(),
            Self::Stored(i, _) => ctx
                .media
                .entries()
                .get(i)
                .map(|e| e.size)
                .unwrap_or_default(),
            Self::Wallpaper(_) => 1280 * 800 * 3,
        }
    }

    fn size(self, p: &Profile, ctx: &Context<'_>) -> Text<24> {
        if matches!(self,Self::Stored(_,k) if k.container()) {
            return Text::new();
        }
        let n = self.bytes(p, ctx);
        if n < 1024 {
            text!(24, "{} B", n)
        } else if n < 1024 * 1024 {
            text!(24, "{} KB", n.div_ceil(1024))
        } else {
            let (scale, unit) = if n >= 1 << 40 {
                (1u128 << 40, "TB")
            } else if n >= 1 << 30 {
                (1u128 << 30, "GB")
            } else {
                (1u128 << 20, "MB")
            };
            let tenths = (n as u128 * 10 + scale / 2) / scale;
            text!(24, "{}.{} {}", tenths / 10, tenths % 10, unit)
        }
    }
}

pub(super) fn includes(text: &str, needle: &str) -> bool {
    needle.is_empty()
        || text
            .as_bytes()
            .windows(needle.len())
            .any(|part| part.eq_ignore_ascii_case(needle.as_bytes()))
}

#[derive(Default)]
pub struct Browser {
    folder: Folder,
    query: Text<64>,
    filtering: bool,
    sort: Option<Column>,
    descending: bool,
    selected: Option<Item>,
    preview_offset: usize,
    offset: usize,
    last_click: Option<(Item, u64)>,
}

impl Browser {
    pub(super) fn selected_file(&self) -> Option<usize> {
        self.selected.filter(|_| !self.filtering)?.scan_index()
    }

    pub(super) fn selected_program(&self) -> Option<usize> {
        match self.selected {
            Some(Item::Saved(id)) if !self.filtering => Some(id),
            _ => None,
        }
    }

    pub(super) fn selected_note(&self) -> Option<usize> {
        match self.selected {
            Some(Item::Note(i)) if !self.filtering => Some(i),
            _ => None,
        }
    }

    pub fn refresh(&mut self) {
        self.selected = None;
        self.offset = 0;
        self.last_click = None;
    }

    pub fn clear_filter(&mut self) {
        self.query.clear();
        self.filtering = false;
        self.refresh();
    }
}
