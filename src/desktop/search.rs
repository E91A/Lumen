use super::{
    files::{includes, Folder},
    view::{Action, View},
    App, Context, Desktop,
};
use crate::{
    fixed::Text,
    ui::{Font, Symbol},
};
#[derive(Default)]
pub struct Search {
    pub query: Text<64>,
    pub index: usize,
}

#[derive(Clone, Copy)]
struct ResultRow {
    name: Text<64>,
    kind: &'static str,
    icon: Symbol,
    action: Action,
}

impl Desktop {
    fn results(&self, ctx: &Context<'_>) -> impl Iterator<Item = ResultRow> {
        let q = self.search.query;
        let native = App::ALL.map(|app| {
            let title = if let App::Program(slot) = app {
                let task = ctx.task(slot);
                task.surface?;
                ctx.label(slot)
            } else {
                Text::from_str_lossy(app.name())
            };
            Some(ResultRow {
                name: title,
                kind: "Application",
                icon: app.icon(),
                action: Action::Show(app),
            })
        });
        let mut rows = [None;
            crate::compat::catalog::MAX_PROGRAMS
                + crate::profile::library::LIMIT
                + crate::profile::MAX_NOTES
                + crate::ui::wallpaper::NAMES.len()];
        let mut n = 0;
        for folder in [Folder::Programs, Folder::Documents, Folder::Pictures] {
            for i in 0..folder.count(&self.profile, ctx) {
                let item = folder.item(i, &self.profile);
                if n == rows.len() {
                    break;
                }
                rows[n] = Some(ResultRow {
                    name: item.name(&self.profile, ctx),
                    kind: item.kind(),
                    icon: item.icon(),
                    action: Action::File(item),
                });
                n += 1;
            }
        }
        native
            .into_iter()
            .flatten()
            .chain(rows.into_iter().flatten())
            .filter(move |r| {
                includes(r.name.as_str(), q.as_str())
                    || (r.action == Action::Show(App::Games) && super::games::matches(q.as_str()))
            })
    }

    pub(super) fn result(&self, index: usize, ctx: &Context<'_>) -> Option<Action> {
        self.results(ctx).nth(index).map(|row| row.action)
    }

    pub(super) fn draw_search(&self, v: &mut View<'_, '_>, ctx: &Context<'_>) {
        let t = v.theme;
        let r = self.screen.at(
            super::windows::RAIL + 10,
            (self.screen.h - 462) / 2 - 35,
            452,
            462,
        );
        v.c.tint(self.screen, 0x050505, 88);
        v.c.shadow(r, 11);
        v.c.border(r, 11, t.line, t.surface);
        v.bind(r, Action::Focus);
        v.c.symbol(Symbol::Search, r.at(14, 12, 40, 44), 24, t.muted);
        let label = self.search.query.as_str();
        if label.is_empty() {
            v.c.text(
                r.x + 62,
                r.y + 21,
                "Search apps & files",
                Font::Medium,
                t.muted,
            );
        } else {
            let mut start = 0;
            while Font::Title.width(&label[start..]) > r.w - 150 {
                start += label[start..].chars().next().unwrap().len_utf8();
            }
            v.c.text(r.x + 62, r.y + 21, &label[start..], Font::Title, t.ink);
            v.c.fill(
                r.at(64 + Font::Title.width(&label[start..]), 23, 2, 23),
                t.accent,
            );
        }
        v.c.round(r.at(r.w - 61, 20, 43, 27), 7, t.control);
        v.c.label(r.at(r.w - 61, 20, 43, 27), "Esc", Font::SmallBold, t.muted);
        v.bind(r.at(r.w - 61, 20, 43, 27), Action::Dismiss);
        v.c.fill(r.at(0, 66, r.w, 1), t.line);
        let mut count = 0;
        let start = self.search.index.saturating_sub(6);
        for (i, row) in self.results(ctx).enumerate().skip(start).take(7) {
            count += 1;
            let tile = r.at(12, 77 + (i - start) as i32 * 53, r.w - 24, 50);
            let hot = v.bind(tile, Action::Select(i));
            let active = i == self.search.index;
            if active || hot {
                v.c.round(tile, 6, if active { t.selection } else { t.control });
            }
            let glyph = tile.at(8, 0, 32, tile.h);
            let drawn = match row.action {
                Action::File(item) => item.artwork(v.c, glyph, ctx),
                Action::Show(App::Program(slot)) => v.c.program_icon(glyph, ctx.task(slot).icon),
                _ => false,
            };
            if !drawn {
                v.c.symbol(row.icon, glyph, 20, if active { t.accent } else { t.body });
            }
            v.c.truncate(
                tile.at(49, 0, tile.w - 175, tile.h),
                row.name.as_str(),
                Font::Strong,
                t.ink,
            );
            v.c.text(
                tile.right() - Font::Small.width(row.kind) - 18,
                tile.y + 17,
                row.kind,
                Font::Small,
                t.muted,
            );
        }
        if count == 0 {
            v.c.label(r.at(0, 190, r.w, 40), "No matches", Font::Heading, t.muted);
        }
    }
}
