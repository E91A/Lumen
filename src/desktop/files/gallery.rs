use super::{Browse, Browser, Item, Profile};
use crate::{
    desktop::view::{Action, View},
    ui::{wallpaper, Font, Rect, Symbol},
};

impl Browser {
    pub(super) fn gallery(&self, v: &mut View<'_, '_>, area: Rect, items: &[Item], p: &Profile) {
        let t = v.theme;
        let current = Item::Wallpaper(p.preferences.wallpaper as usize);
        let chosen = self
            .selected
            .filter(|item| items.contains(item))
            .or_else(|| items.contains(&current).then_some(current))
            .unwrap_or(items[0]);
        let Item::Wallpaper(selected) = chosen else {
            return;
        };
        let rail = area.at(16, 65, 123, area.h - 84);
        let step = (rail.h / 3).clamp(90, 123);
        let thumb_w = ((step - 38) * 8 / 5).min(106);
        let thumb_h = thumb_w * 5 / 8;
        for (i, &item) in items.iter().enumerate() {
            let Item::Wallpaper(idx) = item else {
                continue;
            };
            let row = rail.at(0, i as i32 * step, rail.w, step - 4);
            let selected = item == chosen;
            let hot = v.bind(row, Action::Browse(Browse::Row(item)));
            if hot || selected {
                v.c.round(row, 6, if selected { t.selection } else { t.hover });
            }
            let img = row.at((row.w - thumb_w) / 2, 7, thumb_w, thumb_h);
            wallpaper::draw(v.c, img, idx);
            v.c.label(
                row.at(0, thumb_h + 8, row.w, 24),
                wallpaper::NAMES[idx],
                Font::SmallBold,
                if selected { t.accent } else { t.body },
            );
        }
        let viewer = area.at(154, 66, area.w - 174, area.h - 133);
        v.c.round(viewer, 5, t.control);
        let w = (viewer.w - 12).min((viewer.h - 12) * 8 / 5);
        let h = w * 5 / 8;
        let img = viewer.at((viewer.w - w) / 2, (viewer.h - h) / 2, w, h);
        let hot = v.bind(img, Action::Browse(Browse::Preview(chosen)));
        wallpaper::draw(v.c, img, selected);
        if hot {
            let magnify = img.at(img.w - 41, 9, 32, 32);
            v.c.glass(magnify, 5, 0x0b0b0c, 180);
            v.c.symbol(Symbol::Search, magnify, 16, 0xffffff);
        }
        let info = area.at(154, area.h - 60, area.w - 174, 50);
        v.c.text(
            info.x,
            info.y + 3,
            wallpaper::NAMES[selected],
            Font::Strong,
            t.ink,
        );
        v.c.text(info.x, info.y + 26, "1280 × 800", Font::Small, t.muted);
        let apply = info.at(info.w - 145, 9, 145, 32);
        if chosen == current {
            v.c.symbol(Symbol::Check, apply.at(0, 0, 22, 32), 16, t.good);
            v.c.label(
                apply.at(21, 0, 124, 32),
                "Current wallpaper",
                Font::SmallBold,
                t.muted,
            );
        } else {
            v.button(apply, "Set wallpaper", Action::File(chosen), true);
        }
    }
}
