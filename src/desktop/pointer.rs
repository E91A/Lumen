use super::{
    files::Browse,
    view::{Action, Hit, Regions},
    Context, Desktop, Overlay,
};
use crate::input::Motion;

impl Desktop {
    fn damage_hover(&mut self, hit: Hit) {
        let area = match hit.action {
            Action::Focus | Action::Move | Action::EditBody | Action::Dismiss => return,
            Action::Web(super::browser::Web::Link(_)) => {
                self.windows.window(super::App::Browser).bounds
            }
            Action::File(_) if hit.app == Some(super::App::Files) => {
                let w = self.windows.window(super::App::Files).bounds;
                crate::ui::Rect::new(w.x, hit.rect.y - 3, w.w, hit.rect.h + 6)
            }
            _ => hit.rect.inset(-4),
        };
        self.damage.add(area);
    }

    pub fn pointer_event(&mut self, motion: Motion, regions: &Regions, ctx: &Context<'_>) {
        self.pointer.x = (self.pointer.x + motion.dx).clamp(0, self.screen.w - 1);
        self.pointer.y = (self.pointer.y + motion.dy).clamp(0, self.screen.h - 1);
        let pressed = motion.left && !self.left_down;
        let released = !motion.left && self.left_down;
        let secondary = motion.right && !self.right_down;
        self.left_down = motion.left;
        self.right_down = motion.right;
        if !pressed && (motion.left || released) {
            let bounds = self.windows.window(super::App::Browser).bounds;
            let area = super::chrome::content(bounds);
            let allowed = self.overlay == Overlay::None && ctx.modal().is_none();
            if self
                .reader
                .drag_scroll(area, self.pointer, motion.left && allowed)
            {
                self.damage.add(area);
                return;
            }
        }
        if self.windows.dragging() {
            if motion.dx != 0 || motion.dy != 0 {
                self.damage.add(self.windows.motion(self.pointer));
            }
            if released {
                let old = self.windows;
                self.windows.end(self.pointer);
                self.stack_changed(&old);
            }
            return;
        }
        let target = regions.hit(self.pointer);
        if !ctx.web_frame.is_empty() {
            let area = super::chrome::content(self.windows.window(super::App::Browser).bounds);
            let here = target.is_some_and(|t| t.action == Action::Web(super::browser::Web::Page));
            if self
                .reader
                .page_hover(ctx.web_frame, area, here.then_some(self.pointer))
            {
                self.damage.add(super::browser::footer(area));
            }
        }
        if motion.wheel != 0
            && self.overlay == Overlay::None
            && ctx.modal().is_none()
            && target.and_then(|hit| hit.app) == Some(super::App::Terminal)
        {
            let bounds = self.windows.window(super::App::Terminal).bounds;
            self.terminal
                .scroll(motion.wheel * 3, super::chrome::content(bounds), ctx);
            self.invalidate(super::App::Terminal);
            return;
        }
        if motion.wheel != 0
            && self.overlay == Overlay::None
            && ctx.modal().is_none()
            && target.and_then(|hit| hit.app) == Some(super::App::Browser)
        {
            let bounds = self.windows.window(super::App::Browser).bounds;
            self.reader.wheel(
                super::chrome::content(bounds),
                self.pointer,
                motion.wheel * 86,
            );
            self.invalidate(super::App::Browser);
            return;
        }
        if motion.wheel != 0 && matches!(self.overlay, Overlay::Preview(_)) && ctx.modal().is_none()
        {
            self.browse(Browse::PreviewScroll(motion.wheel * 3), ctx);
            self.refresh();
            return;
        }
        if motion.wheel != 0
            && self.overlay == Overlay::None
            && ctx.modal().is_none()
            && target.and_then(|hit| hit.app) == Some(super::App::Files)
        {
            self.browse(Browse::Scroll(motion.wheel * 3), ctx);
            self.invalidate(super::App::Files);
            return;
        }
        if target != self.hover {
            if let Some(old) = self.hover {
                self.damage_hover(old);
            }
            if let Some(new) = target {
                self.damage_hover(new);
            }
            self.hover = target;
        }
        if pressed {
            if let Some(hit) = target {
                self.perform(hit.action, hit.app, ctx);
            }
        } else if secondary && ctx.modal().is_none() {
            if self.overlay != Overlay::None {
                self.dismiss();
            } else if let Some(Hit {
                action: Action::Browse(Browse::Row(item)) | Action::File(item),
                app,
                ..
            }) = target
            {
                self.perform(Action::Browse(Browse::Menu(item)), app, ctx);
            } else if target.is_none() {
                self.overlay = Overlay::Quick;
            }
            self.refresh();
        }
    }
}
