use super::{
    view::{Action, View},
    Context,
};
use crate::{
    profile::Preferences,
    ui::{wallpaper, Font, Rect, Symbol},
};

pub fn draw(v: &mut View<'_, '_>, area: Rect, p: Preferences, ctx: &Context<'_>) {
    let t = v.theme;
    let r = area.inset(26);
    v.c.text(r.x, r.y - 4, "Appearance", Font::Large, t.ink);
    v.button(
        r.at(r.w - 196, -5, 90, 30),
        "Security",
        Action::Show(super::App::Security),
        false,
    );
    v.button(
        r.at(r.w - 97, -5, 97, 30),
        "Devices",
        Action::Show(super::App::Devices),
        false,
    );
    let step = (r.w + 14) / 3;
    let height = (r.h - 276).clamp(88, 143);
    for (i, name) in wallpaper::NAMES.iter().enumerate() {
        let tile = r.at(i as i32 * step, 38, step - 14, height);
        let hot = v.bind(tile, Action::Wallpaper(i as u8));
        let on = p.wallpaper as usize == i;
        v.c.round(
            tile.inset(-3),
            10,
            if on {
                t.accent
            } else if hot {
                t.muted
            } else {
                t.surface
            },
        );
        v.c.round(tile, 8, t.control);
        wallpaper::draw(v.c, tile.inset(5), i);
        if on {
            v.c.dot(tile.right() - 23, tile.y + 23, 12, t.accent);
            v.c.symbol(
                Symbol::Check,
                tile.at(tile.w - 35, 11, 24, 24),
                16,
                t.surface,
            );
        }
        v.c.label(
            tile.at(0, height + 9, tile.w, 23),
            name,
            Font::Bold,
            if on { t.accent } else { t.body },
        );
    }
    let top = height + 88;
    for (i, (label, a, b, state, action)) in [
        ("Window theme", "Light", "Dark", p.dark, Action::Theme),
        ("Keyboard", "US", "FR", p.french, Action::Keyboard),
        (
            "Web language",
            "English",
            "Français",
            p.web_french,
            Action::WebLanguage,
        ),
        (
            "File spacing",
            "Standard",
            "Compact",
            p.list_view,
            Action::Layout,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let row = r.at(0, top + i as i32 * 44, r.w, 44);
        v.c.fill(row.at(0, 0, row.w, 1), t.line);
        v.c.text(row.x, row.y + 12, label, Font::Strong, t.ink);
        let controls = row.at(row.w - 180, 4, 180, 36);
        v.c.round(controls, 9, t.control);
        v.option(
            controls.at(3, 3, 86, 30),
            a,
            !state,
            if state { action } else { Action::Focus },
        );
        v.option(
            controls.at(91, 3, 86, 30),
            b,
            state,
            if state { Action::Focus } else { action },
        );
    }
    let status = if ctx.stats.writable {
        "Preferences are saved on this device."
    } else {
        "Profile disk offline. Changes last for this session."
    };
    if top + 198 <= r.h {
        v.c.text(r.x, r.bottom() - 11, status, Font::Small, t.muted);
    }
}
