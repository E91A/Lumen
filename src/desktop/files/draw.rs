use super::{Browse, Browser, Column, Context, Folder, Item, Profile};
use crate::{
    desktop::view::{Action, View},
    text,
    ui::{wallpaper, Font, Rect, Symbol},
};

const TABS: i32 = 50;
const HEAD: i32 = 34;
const FOOT: i32 = 37;

fn height(p: &Profile) -> i32 {
    if p.preferences.list_view {
        27
    } else {
        33
    }
}

pub(super) fn capacity(area: Rect, p: &Profile) -> usize {
    ((area.h - TABS - HEAD - FOOT) / height(p)).max(1) as usize
}

fn column(area: Rect, id: Column) -> Rect {
    let kind = area.w * 52 / 100;
    let size = area.w - 176;
    match id {
        Column::Name => area.at(20, 0, kind - 26, area.h),
        Column::Kind => area.at(kind, 0, size - kind - 5, area.h),
        Column::Size => area.at(size, 0, 80, area.h),
    }
}

fn file_action(
    v: &mut View<'_, '_>,
    link: Rect,
    action: Browse,
    icon: Symbol,
    name: &str,
    key: &str,
) {
    let t = v.theme;
    if v.bind(link, Action::Browse(action)) {
        v.c.round(link, 5, t.hover);
    }
    v.c.symbol(icon, link.at(2, 0, 22, 28), 14, t.muted);
    v.c.text(link.x + 27, link.y + 6, name, Font::SmallBold, t.body);
    v.c.label(link.at(86, 0, 48, 28), key, Font::Caption, t.muted);
}

impl Browser {
    pub fn toolbar(&self, v: &mut View<'_, '_>, bar: Rect, active: bool) {
        let t = v.theme;
        let width = (bar.w - 322).clamp(205, 316);
        let r = bar.at((bar.w - width) / 2, 10, width, 32);
        let hot = v.bind(r, Action::Browse(Browse::Search));
        let focused = self.filtering && active;
        let border = if focused {
            t.accent
        } else if hot {
            t.muted
        } else {
            t.line
        };
        v.c.border(r, 7, border, t.control);
        v.c.symbol(
            Symbol::Search,
            r.at(5, 0, 28, 32),
            16,
            if focused { t.accent } else { t.muted },
        );
        let query = self.query.as_str();
        let f = Font::Body;
        let start = f.suffix(query, r.w - 74);
        let visible = &query[start..];
        if query.is_empty() {
            v.c.text(r.x + 36, r.y + 8, "Search files", f, t.muted);
            if !focused {
                v.c.label(r.at(r.w - 57, 0, 51, 32), "Ctrl F", Font::Caption, t.muted);
            }
        } else {
            v.c.text(r.x + 36, r.y + 8, visible, f, t.ink);
            v.tool(
                r.at(r.w - 29, 3, 26, 26),
                Action::Browse(Browse::Clear),
                Symbol::Close,
                14,
                false,
            );
        }
        if focused {
            v.c.fill(r.at(34 + f.width(visible), 8, 1, 16), t.accent);
        }
    }

    fn tabs(&self, v: &mut View<'_, '_>, r: Rect) {
        let t = v.theme;
        let mut x = 20;
        v.c.fill(r.at(0, r.h - 1, r.w, 1), t.line);
        for folder in Folder::ALL {
            let label = folder.name();
            let width = Font::Bold.width(label);
            let area = r.at(x - 10, 0, width + 20, r.h);
            let hot = v.bind(area, Action::Browse(Browse::Folder(folder)));
            let active = self.folder == folder;
            v.c.label(
                area,
                label,
                Font::Bold,
                if active || hot { t.ink } else { t.muted },
            );
            if active {
                v.c.fill(r.at(x, r.h - 2, width, 2), t.accent);
            }
            x += width + 26;
        }
        if self.folder == Folder::Drives {
            let up = r.at(r.w - 117, 10, 58, 30);
            v.button(up, "Up", Action::Browse(Browse::Up), false);
            v.tool(
                r.at(r.w - 50, 10, 32, 30),
                Action::Browse(Browse::Rescan),
                Symbol::Reload,
                17,
                false,
            );
            return;
        }
        let new = r.at(r.w - 125, 10, 106, 30);
        let hot = v.bind(new, Action::New);
        v.c.round(new, 6, if hot { t.hover } else { t.control });
        v.c.symbol(Symbol::Plus, new.at(6, 0, 25, new.h), 16, t.body);
        v.c.label(new.at(29, 0, 69, new.h), "New note", Font::Bold, t.ink);
    }

    fn header(&self, v: &mut View<'_, '_>, r: Rect) {
        let t = v.theme;
        for id in [Column::Name, Column::Kind, Column::Size] {
            let cell = column(r, id);
            let hot = v.bind(cell, Action::Browse(Browse::Sort(id)));
            let sorted = self.sort == Some(id);
            let color = if hot || sorted { t.ink } else { t.muted };
            let caption = id.label();
            let width = Font::SmallBold.width(caption);
            let x = if id == Column::Size {
                cell.right() - width - 13
            } else {
                cell.x
            };
            v.c.text(x, cell.y + 9, caption, Font::SmallBold, color);
            if hot || sorted {
                let icon = if sorted && self.descending {
                    Symbol::Down
                } else {
                    Symbol::Up
                };
                v.c.symbol(
                    icon,
                    Rect::new(x + width + 2, cell.y, 14, cell.h),
                    14,
                    color,
                );
            }
        }
        v.c.fill(r.at(20, r.h - 1, r.w - 40, 1), t.line);
    }

    fn row(&self, v: &mut View<'_, '_>, r: Rect, item: Item, p: &Profile, ctx: &Context<'_>) {
        let t = v.theme;
        let area = r.at(8, 0, r.w - 16, r.h);
        let hot = v.bind(area, Action::Browse(Browse::Row(item)));
        let selected = self.selected == Some(item);
        let action = r.at(r.w - 81, 1, 61, r.h - 2);
        let over_action = v.bind(action, Action::File(item));
        if selected || hot || over_action {
            v.c.round(area, 5, if selected { t.selection } else { t.hover });
        }
        let name = column(r, Column::Name);
        let kind = column(r, Column::Kind);
        let size = column(r, Column::Size);
        match item {
            Item::Wallpaper(i) => {
                let thumb = name.at(0, (r.h - 14) / 2, 22, 14);
                v.c.border(thumb.inset(-1), 2, t.line, t.control);
                wallpaper::draw(v.c, thumb, i);
            }
            _ => {
                let color = match item {
                    _ if selected => t.accent,
                    Item::Executable(_)
                    | Item::Saved(_)
                    | Item::Stored(_, super::Kind::Executable)
                        if t.dark =>
                    {
                        0x93bdc9
                    }
                    Item::Executable(_)
                    | Item::Saved(_)
                    | Item::Stored(_, super::Kind::Executable) => 0x32677b,
                    _ => t.body,
                };
                let region = name.at(0, 0, 20, r.h);
                if !item.artwork(v.c, region, ctx) {
                    v.c.symbol(item.icon(), region, 18, color);
                }
            }
        }
        v.c.truncate(
            name.at(31, 0, name.w - 40, r.h),
            item.name(p, ctx).as_str(),
            Font::Body,
            t.ink,
        );
        v.c.truncate(kind, item.kind(), Font::Body, t.muted);
        let bytes = item.size(p, ctx);
        let w = Font::Body.width(bytes.as_str());
        v.c.truncate(
            size.at(size.w - w - 13, 0, w, r.h),
            bytes.as_str(),
            Font::Body,
            t.muted,
        );
        let active = matches!(item,Item::Wallpaper(id) if p.preferences.wallpaper as usize==id);
        if active {
            v.c.symbol(Symbol::Check, action, 16, t.good);
        } else if hot || over_action || selected {
            let label = item.verb();
            let fg = if selected || over_action {
                t.accent
            } else {
                t.ink
            };
            v.c.label(action, label, Font::SmallBold, fg);
            if over_action {
                let w = Font::SmallBold.width(label);
                v.c.fill(action.at((action.w - w) / 2, action.h / 2 + 9, w, 1), fg);
            }
        }
    }

    pub fn draw(&self, v: &mut View<'_, '_>, area: Rect, p: &Profile, ctx: &Context<'_>) {
        self.tabs(v, area.at(0, 0, area.w, TABS));
        let rows = self.rows(p, ctx);
        let all = rows.items();
        if self.folder == Folder::Pictures && !all.is_empty() {
            self.gallery(v, area, all, p);
            return;
        }
        let head = area.at(0, TABS, area.w, HEAD);
        if self.folder == Folder::Drives {
            let t = v.theme;
            let path = ctx
                .media
                .directory
                .map(|dir| dir.path.as_str())
                .unwrap_or_default();
            let title = if path.is_empty() {
                "Connected drives"
            } else {
                path
            };
            let mut first = 0;
            while first < title.len() && Font::SmallBold.width(&title[first..]) > area.w - 182 {
                first += title[first..].chars().next().unwrap().len_utf8();
            }
            let shown = if first == 0 {
                text!(200, "{}", title)
            } else {
                text!(200, "…{}", &title[first..])
            };
            v.c.truncate(
                head.at(20, 0, area.w - 147, HEAD),
                shown.as_str(),
                Font::SmallBold,
                t.body,
            );
            v.c.label(
                head.at(area.w - 110, 0, 96, HEAD),
                "Read only",
                Font::Small,
                t.muted,
            );
            v.c.fill(head.at(18, HEAD - 1, area.w - 36, 1), t.line);
        } else {
            self.header(v, head);
        }
        let lines = capacity(area, p);
        let first = rows.first(self.offset, lines);
        let shown = &all[first..(first + lines).min(all.len())];
        let h = height(p);
        for (i, &item) in shown.iter().enumerate() {
            self.row(
                v,
                area.at(0, TABS + HEAD + i as i32 * h, area.w, h),
                item,
                p,
                ctx,
            );
        }
        let t = v.theme;
        if shown.is_empty() && self.folder == Folder::Drives && self.query.is_empty() {
            let root = ctx.media.directory.is_none_or(|d| d.path.is_empty());
            let title = if root {
                "No readable drives"
            } else {
                "This folder is empty"
            };
            let detail = if root {
                "Connect a FAT32 or exFAT drive before starting Lumen."
            } else {
                "Use Up or Backspace to return."
            };
            v.c.label(
                area.at(0, area.h / 2 - 24, area.w, 32),
                title,
                Font::Strong,
                t.ink,
            );
            v.c.label(
                area.at(0, area.h / 2 + 13, area.w, 32),
                detail,
                Font::Body,
                t.muted,
            );
        } else if shown.is_empty() {
            let message = area.at(0, area.h / 2 - 24, area.w, 32);
            v.c.label(message, "No matching files", Font::Strong, t.ink);
            v.button(
                area.at(area.w / 2 - 60, area.h / 2 + 20, 120, 31),
                "Clear search",
                Action::Browse(Browse::Clear),
                false,
            );
        }
        let foot = area.at(0, area.h - FOOT, area.w, FOOT);
        v.c.fill(foot.at(0, 0, foot.w, 1), t.line);
        let label = if all.len() > lines {
            text!(
                48,
                "{}–{} of {} files",
                first + 1,
                first + shown.len(),
                all.len()
            )
        } else if all.len() == 1 {
            text!(48, "1 file")
        } else {
            text!(48, "{} files", all.len())
        };
        v.c.text(
            foot.x + 20,
            foot.y + 10,
            label.as_str(),
            Font::Small,
            t.muted,
        );
        if let Some(item) = self.selected {
            let other = matches!(item, Item::Stored(_, super::Kind::Other));
            if !other {
                file_action(
                    v,
                    foot.at(146, 4, 136, 28),
                    Browse::Preview(item),
                    Symbol::Search,
                    "Preview",
                    "Space",
                );
            }
            if let Some(id) = item.scan_index() {
                let x = if other { 146 } else { 292 };
                if x + 136 <= foot.w - if all.len() > lines { 106 } else { 20 } {
                    file_action(
                        v,
                        foot.at(x, 4, 136, 28),
                        Browse::Check(id),
                        Symbol::Shield,
                        "Scan file",
                        "Ctrl+I",
                    );
                }
            }
        } else if self.folder == Folder::Drives {
            let info = if ctx.media.directory.is_some_and(|d| d.truncated) {
                "Showing the first 128 entries"
            } else {
                "Double-click to open    ·    Backspace to go up"
            };
            v.c.truncate(
                foot.at(147, 0, foot.w - 255, FOOT),
                info,
                Font::Small,
                t.muted,
            );
        } else if !all.is_empty() {
            v.c.text(
                foot.x + 148,
                foot.y + 10,
                "Double-click to open    ·    Space to preview",
                Font::Small,
                t.muted,
            );
        }
        if all.len() > lines {
            let list = area.at(area.w - 7, TABS + HEAD + 3, 4, lines as i32 * h - 6);
            let thumb = list.h * lines as i32 / all.len() as i32;
            let position = (list.h - thumb) * first as i32 / (all.len() - lines) as i32;
            v.c.round(list.at(0, position, 4, thumb), 2, t.muted);
            for (next, icon, offset, enabled) in [
                (false, Symbol::Up, 102, first > 0),
                (true, Symbol::Down, 62, first + shown.len() < all.len()),
            ] {
                let r = foot.at(foot.w - offset, 4, 32, 28);
                if enabled {
                    v.tool(r, Action::Browse(Browse::Page(next)), icon, 16, false);
                } else {
                    v.c.symbol(icon, r, 16, t.line);
                }
            }
        }
    }
}
