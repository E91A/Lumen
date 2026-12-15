use super::{
    view::{Action, View},
    windows::Placement,
    App, Context, Desktop,
};
use crate::ui::{Font, Rect, Symbol};

pub const TITLEBAR: i32 = 54;

pub fn content(bounds: Rect) -> Rect {
    bounds.at(1, TITLEBAR, bounds.w - 2, bounds.h - TITLEBAR - 1)
}

impl Desktop {
    pub(super) fn window(&self, v: &mut View<'_, '_>, app: App, ctx: &Context<'_>) {
        let win = self.windows.window(app);
        let r = win.bounds;
        let active = self.active() == Some(app);
        let t = v.theme;
        v.owner = Some(app);
        v.bind(r, Action::Focus);
        if v.c.visible(r.inset(-36)) {
            let inside = r.inset(11);
            let area = v.c.damage();
            if area.intersect(inside) == area {
                v.c.fill(area, t.surface);
            } else {
                v.c.shadow(r, 11);
                v.c.border(
                    r,
                    11,
                    if active && t.dark { 0x49494c } else { t.line },
                    t.surface,
                );
            }
        }
        let bar = r.at(1, 1, r.w - 2, TITLEBAR - 1);
        v.bind(bar, Action::Move);
        let glyph = bar.at(16, 0, 24, bar.h);
        let task = match app {
            App::Program(slot) => Some(ctx.task(slot)),
            _ => None,
        };
        if !task.is_some_and(|p| v.c.program_icon(glyph, p.icon)) {
            v.c.symbol(app.icon(), glyph, 20, if active { t.ink } else { t.muted });
        }
        let title = task.map(|p| p.title()).unwrap_or(app.name());
        v.c.truncate(
            bar.at(49, 0, bar.w - 193, bar.h),
            title,
            Font::Strong,
            if active { t.ink } else { t.muted },
        );
        v.c.fill(bar.at(0, bar.h - 1, bar.w, 1), t.line);
        if app == App::Files {
            self.files.toolbar(v, bar, active);
        }
        for (i, (action, s)) in [
            (Action::Minimize, Symbol::Minimize),
            (
                Action::Maximize,
                if win.placement == Placement::Maximized {
                    Symbol::Restore
                } else {
                    Symbol::Maximize
                },
            ),
            (Action::Close, Symbol::Close),
        ]
        .into_iter()
        .enumerate()
        {
            let r = bar.at(bar.w - 132 + 41 * i as i32, 9, 39, 34);
            let hot = v.bind(r, action);
            let close = hot && action == Action::Close;
            if hot {
                v.c.round(r, 6, if close { 0xc94035 } else { t.hover });
            }
            v.c.symbol(
                s,
                r,
                if action == Action::Close { 18 } else { 16 },
                if close { 0xffffff } else { t.body },
            );
        }
        let area = content(r);
        match app {
            App::Files => self.files.draw(v, area, &self.profile, ctx),
            App::Notes => self
                .editor
                .draw(v, area, &self.profile, ctx, self.save_pending()),
            App::Terminal => self.terminal.draw(v, area, ctx),
            App::Calculator => self.calc.draw(v, area),
            App::Settings => super::settings::draw(v, area, self.profile.preferences, ctx),
            App::Activity => super::activity::draw(v, area, ctx),
            App::Security => super::security::draw(v, area, ctx),
            App::Devices => super::hardware::draw(v, area, ctx, self.reader.connection().as_str()),
            App::Browser => self.reader.draw(v, area, ctx.web_frame),
            App::Program(slot) => super::program::draw(v, area, ctx.task(slot), active),
            App::Games => super::games::draw(v, area, ctx, self.client),
        }
        if win.placement == Placement::Floating {
            let corner = r.at(r.w - 19, r.h - 19, 18, 18);
            let hot = v.bind(corner, Action::Resize);
            for (dx, dy) in [(0, 0), (-4, 0), (0, -4)] {
                v.c.dot(
                    corner.x + 8 + dx,
                    corner.y + 8 + dy,
                    1,
                    if hot { t.accent } else { t.muted },
                );
            }
        }
        v.owner = None;
    }
}
