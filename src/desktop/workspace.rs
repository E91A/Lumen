use super::{
    view::{Action, View},
    windows::{RAIL, WORKSPACES},
    App, Context, Desktop, Overlay,
};
use crate::ui::{theme::ORANGE, Font, Icon, Rect, Symbol};

const WHITE: u32 = 0xfafafa;
const ORDER: [App; 7] = [
    App::Files,
    App::Browser,
    App::Terminal,
    App::Notes,
    App::Calculator,
    App::Activity,
    App::Settings,
];

impl Desktop {
    pub(super) fn shell(&self, v: &mut View<'_, '_>, ctx: &Context<'_>) {
        self.rail(v);
        if self.active().is_none() {
            self.home(v, ctx);
        } else {
            v.c.label(
                self.clock_area(),
                ctx.clock.time.as_str(),
                Font::Medium,
                WHITE,
            );
        }
        let n = ctx
            .tasks
            .iter()
            .filter(|task| task.surface.is_some())
            .count() as i32;
        let width = ((self.screen.w - RAIL - 187 - 288) / n.max(1) - 6).clamp(36, 202);
        let mut x = RAIL + 187;
        for slot in super::Slot::ALL {
            let task = ctx.task(slot);
            if task.surface.is_none() {
                continue;
            }
            let app = App::Program(slot);
            let area = self.screen.at(x, self.screen.h - 61, width, 38);
            let hot = v.bind(area, Action::Toggle(app));
            let active = self.active() == Some(app);
            v.c.glass(area, 7, 0x151516, if hot { 238 } else { 178 });
            let glyph = area.at(8, 0, 24, 38);
            if !v.c.program_icon(glyph, task.icon) {
                v.c.symbol(Symbol::Apps, glyph, 18, if active { ORANGE } else { WHITE });
            }
            if width > 60 {
                v.c.truncate(
                    area.at(40, 0, width - 48, 38),
                    ctx.label(slot).as_str(),
                    Font::Strong,
                    WHITE,
                );
            }
            if active {
                v.c.round(area.at(10, 36, width - 20, 2), 1, ORANGE);
            }
            x += width + 6;
        }
        self.status(v);
    }

    fn rail(&self, v: &mut View<'_, '_>) {
        let bar = self.screen.at(0, 0, RAIL, self.screen.h);
        v.c.fill(bar, 0x0d0d0e);
        v.c.fill(bar.at(RAIL - 1, 0, 1, bar.h), 0x2a2929);
        let logo = bar.at(7, 11, RAIL - 14, 58);
        if v.bind(logo, Action::Desktop) {
            v.c.round(logo, 9, 0x212123);
        }
        v.c.icon(Icon::Logo, RAIL / 2 - 16, logo.center().y - 16, 32);
        let step = (bar.h / 11).min(68);
        let start = (bar.h - step * 8) / 2;
        for i in 0..8 {
            let (icon, label, action, running, active) = if i == 0 {
                (
                    Symbol::Grid,
                    "Apps",
                    Action::Launcher,
                    false,
                    self.overlay == Overlay::Search,
                )
            } else {
                let app = ORDER[i - 1];
                let w = self.windows.window(app);
                let label = if app == App::Calculator {
                    "Calc"
                } else {
                    app.name()
                };
                (
                    app.icon(),
                    label,
                    Action::Toggle(app),
                    w.open && w.workspace == self.workspace(),
                    self.active() == Some(app),
                )
            };
            let tile = bar.at(1, start + i as i32 * step, RAIL - 3, step);
            let hot = v.bind(tile, action);
            if hot {
                v.c.round(tile.inset(4), 8, 0x232326);
            }
            if active {
                v.c.fill(tile.at(0, (step - 32) / 2, 3, 32), ORANGE);
            } else if running {
                v.c.dot(6, tile.center().y - 5, 2, 0x9c9b9d);
            }
            let top = (step - 43) / 2;
            v.c.symbol(icon, tile.at(0, top, tile.w, 26), 24, WHITE);
            v.c.label(
                tile.at(0, top + 29, tile.w, 14),
                label,
                Font::Caption,
                if hot || active { WHITE } else { 0xbcbcc0 },
            );
        }
        let power = bar.at(12, bar.h - 66, RAIL - 24, 48);
        if v.bind(power, Action::Power) {
            v.c.round(power, 9, 0x40251d);
        }
        v.c.symbol(Symbol::Power, power, 24, WHITE);
    }

    pub(super) fn home_clock(&self) -> Rect {
        Rect::new(
            self.screen.w / 22 + RAIL - 14,
            self.screen.h * 27 / 100 + 10,
            320,
            156,
        )
    }

    pub(super) fn corner_clock(&self) -> Rect {
        self.screen
            .at(self.screen.w - 272, self.screen.h - 61, 66, 38)
    }

    pub(super) fn clock_area(&self) -> Rect {
        if self.active().is_none() {
            self.home_clock()
        } else {
            self.corner_clock()
        }
    }

    fn home(&self, v: &mut View<'_, '_>, ctx: &Context<'_>) {
        let area = self.clock_area();
        let x = area.x + 14;
        let y = area.y - 10;
        let name = [
            "D E S K T O P       /       0 1",
            "D E S K T O P       /       0 2",
            "D E S K T O P       /       0 3",
        ][self.workspace() as usize];
        v.c.fill(Rect::new(x, y, 11, 11), ORANGE);
        v.c.text(x + 24, y - 3, name, Font::Text, WHITE);
        v.c.text(x - 5, y + 9, ctx.clock.time.as_str(), Font::Clock, WHITE);
        v.c.text(x, y + 131, ctx.clock.date.as_str(), Font::Date, WHITE);

        let line = Rect::new(x, y + 206, 276, 51);
        let hot = v.bind(line, Action::Find);
        v.c.symbol(Symbol::Search, line.at(-1, 0, 21, 49), 20, WHITE);
        v.c.text(
            x + 32,
            line.y + 15,
            "Search apps & files",
            Font::Light,
            WHITE,
        );
        for (offset, width, caption) in [(190, 32, "Ctrl"), (229, 47, "Space")] {
            let key = line.at(offset, 14, width, 21);
            v.c.border(key, 4, 0x767679, 0x131314);
            v.c.label(key, caption, Font::Caption, WHITE);
        }
        v.c.fill(
            line.at(0, 50, line.w, 1),
            if hot { ORANGE } else { 0x807f80 },
        );
    }

    pub(super) fn network_icon(&self) -> Rect {
        Rect::new(self.screen.w - 201, self.screen.h - 61, 36, 38)
    }

    fn status(&self, v: &mut View<'_, '_>) {
        let y = self.screen.h - 61;
        for n in 0..WORKSPACES {
            let r = Rect::new(RAIL + 28 + 44 * i32::from(n), y, 42, 38);
            let hot = v.bind(r, Action::Workspace(n));
            if hot {
                v.c.glass(r, 5, WHITE, 20);
            }
            v.c.label(r, ["01", "02", "03"][n as usize], Font::Medium, WHITE);
            if n == self.workspace() {
                v.c.fill(r.at(6, 33, 30, 2), ORANGE);
            }
        }
        let x = self.screen.w - 161;
        let network = self.network_icon();
        if v.bind(network, Action::Show(App::Devices)) {
            v.c.glass(network, 6, WHITE, 28);
        }
        v.c.symbol(
            Symbol::Wifi,
            network,
            18,
            if self.reader.online() { ORANGE } else { WHITE },
        );
        let shield = Rect::new(x, y, 36, 38);
        if v.bind(shield, Action::Show(App::Security)) {
            v.c.glass(shield, 6, WHITE, 28);
        }
        v.c.symbol(Symbol::Shield, shield, 18, WHITE);
        let keyboard = Rect::new(x + 40, y, 65, 38);
        if v.bind(keyboard, Action::Keyboard) {
            v.c.glass(keyboard, 6, WHITE, 28);
        }
        v.c.symbol(Symbol::Keyboard, keyboard.at(0, 0, 31, 38), 20, WHITE);
        v.c.label(
            keyboard.at(30, 0, 35, 38),
            if self.profile.preferences.french {
                "FR"
            } else {
                "US"
            },
            Font::Text,
            WHITE,
        );
        let quick = Rect::new(x + 111, y, 36, 38);
        if v.bind(quick, Action::Quick) {
            v.c.glass(quick, 6, WHITE, 28);
        }
        v.c.symbol(Symbol::Tune, quick, 20, WHITE);
    }
}
