use super::{includes, Browser, Context, Folder, Item, Profile};
use core::cmp::Ordering;

const MAX_ITEMS: usize = crate::storage::files::MAX_ENTRIES;
const _: () = assert!(
    crate::profile::MAX_NOTES
        + crate::compat::catalog::MAX_PROGRAMS
        + crate::profile::library::LIMIT
        + crate::ui::wallpaper::NAMES.len()
        <= MAX_ITEMS
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Kind,
    Size,
}

impl Column {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Kind => "Type",
            Self::Size => "Size",
        }
    }
}

pub(super) struct Rows {
    entries: [Item; MAX_ITEMS],
    len: usize,
}

impl Rows {
    pub fn items(&self) -> &[Item] {
        &self.entries[..self.len]
    }

    pub fn first(&self, offset: usize, lines: usize) -> usize {
        offset.min(self.len.saturating_sub(lines))
    }
}

impl Browser {
    pub(super) fn rows(&self, p: &Profile, ctx: &Context<'_>) -> Rows {
        let mut rows = Rows {
            entries: [Item::Note(0); MAX_ITEMS],
            len: 0,
        };
        if self.folder == Folder::Drives {
            for (index, entry) in ctx.media.entries().iter().enumerate() {
                if includes(entry.name.as_str(), self.query.as_str()) {
                    rows.entries[rows.len] = Item::Stored(index, entry.kind);
                    rows.len += 1;
                }
            }
        }
        for folder in Folder::GROUPS {
            if self.folder != Folder::Home && self.folder != folder {
                continue;
            }
            for index in 0..folder.count(p, ctx) {
                let item = folder.item(index, p);
                if rows.len < MAX_ITEMS
                    && (self.query.is_empty()
                        || includes(item.name(p, ctx).as_str(), self.query.as_str()))
                {
                    rows.entries[rows.len] = item;
                    rows.len += 1;
                }
            }
        }
        if let Some(column) = self.sort {
            let by_name = |a: Item, b: Item| {
                let a = a.name(p, ctx);
                let b = b.name(p, ctx);
                a.as_str()
                    .bytes()
                    .map(|c| c.to_ascii_lowercase())
                    .cmp(b.as_str().bytes().map(|c| c.to_ascii_lowercase()))
            };
            rows.entries[..rows.len].sort_unstable_by(|&a, &b| {
                let order = match column {
                    Column::Name => Ordering::Equal,
                    Column::Kind => a.kind().cmp(b.kind()),
                    Column::Size => a.bytes(p, ctx).cmp(&b.bytes(p, ctx)),
                }
                .then_with(|| by_name(a, b));
                if self.descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        rows
    }
}
