use super::{
    files::{Browse, Item},
    windows::Placement,
    App,
};
use crate::ui::{Canvas, Font, Point, Rect, Symbol, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Focus,
    Move,
    Resize,
    Minimize,
    Maximize,
    Close,
    Dismiss,
    Launcher,
    Power,
    Show(App),
    Toggle(App),
    Workspace(u8),
    Theme,
    Layout,
    Keyboard,
    WebLanguage,
    Wallpaper(u8),
    ProgramClick(usize),
    Game(super::games::Client),
    ConfirmGame,
    Desktop,
    Browse(Browse),
    File(Item),
    Find,
    New,
    Save,
    EditTitle,
    EditBody,
    Delete,
    ConfirmDelete,
    Calc(char),
    Stop(super::Slot),
    Accept,
    Select(usize),
    Tile(Placement),
    Quick,
    Shutdown,
    Lock,
    Verify,
    ApprovedRun,
    SaveProgram,
    RemoveProgram(usize),
    ConfirmRemove,
    Sound,
    AppAudio,
    Resolution(crate::devices::Resolution),
    Web(super::browser::Web),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
    pub app: Option<App>,
}

const EMPTY: Hit = Hit {
    rect: Rect::new(0, 0, 0, 0),
    action: Action::Dismiss,
    app: None,
};

pub struct Regions {
    entries: [Hit; 256],
    count: usize,
}

impl Default for Regions {
    fn default() -> Self {
        Self {
            entries: [EMPTY; 256],
            count: 0,
        }
    }
}

impl Regions {
    #[cfg(test)]
    pub(super) fn controls(&self) -> &[Hit] {
        &self.entries[..self.count]
    }

    pub fn hit(&self, p: Point) -> Option<Hit> {
        self.entries[..self.count]
            .iter()
            .rev()
            .find(|h| h.rect.contains(p))
            .copied()
    }

    pub fn clear(&mut self) {
        self.count = 0;
    }

    fn push(&mut self, hit: Hit) {
        if let Some(slot) = self.entries.get_mut(self.count) {
            *slot = hit;
            self.count += 1;
        }
    }
}

pub struct View<'a, 'b> {
    pub c: &'a mut Canvas<'b>,
    pub regions: &'a mut Regions,
    pub hover: Option<Hit>,
    pub owner: Option<App>,
    pub theme: Theme,
}

impl View<'_, '_> {
    pub fn bind(&mut self, r: Rect, action: Action) -> bool {
        let hit = Hit {
            rect: r,
            action,
            app: self.owner,
        };
        self.regions.push(hit);
        self.hover == Some(hit)
    }

    pub fn tool(&mut self, r: Rect, action: Action, s: Symbol, size: i32, active: bool) {
        let hot = self.bind(r, action);
        let t = self.theme;
        if active || hot {
            self.c
                .round(r, 8, if active { t.selection } else { t.hover });
        }
        self.c
            .symbol(s, r, size, if active { t.accent } else { t.body });
    }

    pub fn button(&mut self, r: Rect, label: &str, action: Action, primary: bool) {
        let hot = self.bind(r, action);
        let t = self.theme;
        let (bg, fg) = if primary {
            (
                if hot {
                    0xff814b
                } else {
                    crate::ui::theme::ORANGE
                },
                crate::ui::theme::INK,
            )
        } else {
            (if hot { t.hover } else { t.control }, t.body)
        };
        self.c.round(r, 6, bg);
        self.c.label(r, label, Font::Bold, fg);
    }

    pub fn option(&mut self, r: Rect, label: &str, active: bool, action: Action) {
        let hot = self.bind(r, action);
        let t = self.theme;
        if active || hot {
            self.c.round(r, 7, if active { t.surface } else { t.hover });
        }
        self.c.label(
            r,
            label,
            Font::Bold,
            if active { t.accent } else { t.muted },
        );
    }
}
