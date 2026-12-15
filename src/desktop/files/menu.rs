use super::{Browse, Item};
use crate::{
    desktop::{
        view::{Action, View},
        Desktop,
    },
    ui::{Font, Point, Rect, Symbol},
};

struct Entry {
    label: &'static str,
    key: &'static str,
    icon: Symbol,
    action: Action,
}

impl Desktop {
    pub(in crate::desktop) fn file_menu(&self, v: &mut View<'_, '_>, item: Item, p: Point) {
        let t = v.theme;
        let open = Entry {
            label: match item {
                Item::Wallpaper(_) => "Set wallpaper",
                _ => item.verb(),
            },
            key: "Enter",
            icon: if matches!(item, Item::Executable(_) | Item::Saved(_)) {
                Symbol::Play
            } else {
                item.icon()
            },
            action: Action::File(item),
        };
        let preview = Entry {
            label: "Preview",
            key: "Space",
            icon: Symbol::Search,
            action: Action::Browse(Browse::Preview(item)),
        };
        let rename = if let Item::Note(id) = item {
            Some(Entry {
                label: "Rename",
                key: "F2",
                icon: Symbol::Pen,
                action: Action::Browse(Browse::Rename(id)),
            })
        } else {
            None
        };
        let delete = if let Item::Saved(slot) = item {
            Some(Entry {
                label: "Remove…",
                key: "Del",
                icon: Symbol::Trash,
                action: Action::RemoveProgram(slot),
            })
        } else if let Item::Note(id) = item {
            (self.profile.notes().len() > 1).then_some(Entry {
                label: "Delete…",
                key: "Del",
                icon: Symbol::Trash,
                action: Action::Browse(Browse::Delete(id)),
            })
        } else {
            None
        };
        let scan = item.scan_index().map(|id| Entry {
            label: "Scan file",
            key: "Ctrl+I",
            icon: Symbol::Shield,
            action: Action::Browse(Browse::Check(id)),
        });
        let other = matches!(item, Item::Stored(_, super::Kind::Other));
        let entries = [
            (!other).then_some(open),
            (!other).then_some(preview),
            scan,
            rename,
            delete,
        ];
        let h = entries.iter().flatten().count() as i32 * 36 + 12;
        let menu = Rect::new(
            p.x.min(self.screen.w - 232),
            p.y.min(self.screen.h - h - 12),
            220,
            h,
        );
        v.bind(menu, Action::Focus);
        v.c.shadow(menu, 9);
        v.c.border(menu, 9, t.line, t.surface);
        for (i, e) in entries.into_iter().flatten().enumerate() {
            let row = menu.at(6, 6 + i as i32 * 36, 208, 36);
            if v.bind(row, e.action) {
                v.c.round(row, 5, t.hover);
            }
            let color = if e.icon == Symbol::Trash {
                t.bad
            } else {
                t.body
            };
            v.c.symbol(e.icon, row.at(4, 0, 28, row.h), 16, color);
            v.c.text(row.x + 39, row.y + 9, e.label, Font::Body, color);
            v.c.text(
                row.right() - 12 - Font::Small.width(e.key),
                row.y + 10,
                e.key,
                Font::Small,
                t.muted,
            );
        }
    }
}
