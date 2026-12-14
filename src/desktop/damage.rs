use super::{
    chrome,
    windows::{Windows, FOOT, RAIL},
    Action, App, Desktop, Overlay,
};

impl Desktop {
    pub(super) fn stack_changed(&mut self, old: &Windows) {
        let was = old.active();
        let now = self.active();
        let mut rail = false;
        for app in App::ALL {
            let prev = old.window(app);
            let next = self.windows.window(app);
            let a = prev.visible(old.workspace);
            let b = next.visible(self.workspace());
            let moved = prev.bounds != next.bounds || prev.placement != next.placement;
            if a && (!b || moved) {
                self.damage.add(prev.bounds.inset(-36));
            }
            if b && (!a || moved) {
                self.damage.add(next.bounds.inset(-36));
            }
            if a != b {
                rail = true;
            }
        }
        if was != now {
            if let Some(app) = now {
                self.damage.add(self.windows.window(app).bounds.inset(-36));
            }
            if let Some(app) = was {
                let w = self.windows.window(app);
                if w.visible(self.workspace()) {
                    let b = w.bounds;
                    self.damage.add(b.at(0, 0, b.w, chrome::TITLEBAR + 1));
                    self.damage.add(b.at(0, b.h - 12, b.w, 12));
                    self.damage.add(b.at(0, 0, 2, b.h));
                    self.damage.add(b.at(b.w - 2, 0, 2, b.h));
                }
            }
            if was.is_none() || now.is_none() {
                self.damage.add(self.home_clock().at(-8, -24, 352, 286));
                self.damage.add(self.corner_clock());
            }
            rail = true;
        }
        if rail {
            self.damage.add(self.screen.at(0, 0, RAIL, self.screen.h));
            if [was, now]
                .iter()
                .any(|a| matches!(a, Some(App::Program(_))))
            {
                self.invalidate_tasks();
            }
        }
    }

    pub(super) fn invalidate_tasks(&mut self) {
        self.damage.add(self.screen.at(
            RAIL + 182,
            self.screen.h - FOOT,
            self.screen.w - RAIL - 182,
            FOOT,
        ));
    }

    pub(super) fn action_changed(&mut self, action: Action, stack: &Windows, overlay: Overlay) {
        if self.overlay != overlay || overlay != Overlay::None {
            self.refresh();
            return;
        }
        self.stack_changed(stack);
        match action {
            Action::Focus
            | Action::Move
            | Action::Resize
            | Action::Show(_)
            | Action::Toggle(_)
            | Action::Desktop
            | Action::Close
            | Action::Minimize
            | Action::Maximize
            | Action::Tile(_)
            | Action::ProgramClick(_)
            | Action::Stop(_)
            | Action::Sound
            | Action::Shutdown => (),
            Action::Web(super::browser::Web::Address) => {
                let area = chrome::content(self.windows.window(App::Browser).bounds);
                self.damage.add(super::browser::address_area(area));
            }
            Action::Web(_) => self.invalidate(App::Browser),
            Action::Calc(_) => self.invalidate(App::Calculator),
            Action::Browse(_) | Action::Layout => self.invalidate(App::Files),
            Action::New => {
                self.invalidate(App::Files);
                self.invalidate(App::Notes);
            }
            Action::EditTitle | Action::EditBody | Action::Save => self.invalidate(App::Notes),
            _ => self.refresh(),
        }
    }
}
