use super::{Action, App, Context, Desktop, View};
use crate::ui::{Font, Rect};

impl Desktop {
    pub fn sync_program(&mut self, ctx: &Context<'_>) {
        let modal = ctx.modal().map(|(slot, _)| slot);
        if self.modal != modal {
            self.modal = modal;
            self.refresh();
        }
        for slot in super::Slot::ALL {
            let task = ctx.task(slot);
            let next = task.surface.map(|surface| (task.pid, surface.revision));
            let last = self.program_revision[slot.index()];
            if last == next {
                continue;
            }
            let app = App::Program(slot);
            match task.surface {
                Some(surface) if last.is_none_or(|(pid, _)| pid != task.pid) => {
                    self.windows
                        .show_program(slot, surface.width, surface.height);
                    self.refresh();
                }
                Some(surface) => {
                    if let Some(rect) = last.and_then(|(_, rev)| surface.changes_since(rev)) {
                        let window = self.windows.window(app);
                        if window.visible(self.workspace()) {
                            let area = super::chrome::content(window.bounds);
                            let dirty = rect.move_by(area.x, area.y).intersect(area);
                            if self.active() == Some(app) || !self.covers(dirty) {
                                self.damage.add(dirty);
                            }
                        }
                    } else {
                        self.invalidate(app);
                        self.invalidate_tasks();
                    }
                }
                None => {
                    self.windows.close(app);
                    self.refresh();
                }
            }
            self.program_revision[slot.index()] = next;
        }
    }
}

pub(super) fn draw(v: &mut View<'_, '_>, area: Rect, task: super::Task<'_>) {
    let Some(surface) = task.surface else {
        return;
    };
    let t = v.theme;
    for line in surface.painting.iter().flatten() {
        let r = line.rect.move_by(area.x, area.y).intersect(area);
        if r.empty() {
            continue;
        }
        let text = line.text.as_str();
        let font = if r.h >= 30 { Font::Title } else { Font::Text };
        let color = line
            .color
            .map(|bgr| ((bgr & 255) << 16) | (bgr & 0xff00) | ((bgr >> 16) & 255))
            .unwrap_or(if r.h >= 30 { t.ink } else { t.body });
        let dx = match line.flags & 3 {
            1 => (r.w - font.width(text)) / 2,
            2 => r.w - font.width(text),
            _ => 0,
        };
        let dy = if line.flags & 4 != 0 {
            (r.h - font.size() - 4) / 2
        } else if line.flags & 8 != 0 {
            r.h - font.size() - 4
        } else {
            0
        };
        v.c.clipped(r, |c| c.text(r.x + dx, r.y + dy, text, font, color));
    }
    for (i, item) in surface.controls.iter().enumerate() {
        let Some(control) = item.filter(|item| item.visible) else {
            continue;
        };
        let r = control.rect.move_by(area.x, area.y).intersect(area);
        if r.empty() {
            continue;
        }
        let value = control.text.as_str();
        if control.button {
            let disabled = control.style & 0x0800_0000 != 0;
            let hot = !disabled && v.bind(r, Action::ProgramClick(i));
            let (bg, fg) = if disabled {
                (t.control, t.muted)
            } else if control.style & 15 == 1 {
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
            v.c.clipped(r, |c| {
                c.round(r, 6.min(r.w / 2).min(r.h / 2), bg);
                c.label(r, value, Font::Bold, fg);
            });
        } else {
            let font = if r.h >= 40 && value.chars().count() <= 12 {
                Font::Display
            } else {
                Font::Text
            };
            v.c.clipped(r, |c| match control.style & 31 {
                1 => c.label(r, value, font, t.ink),
                2 => c.text(r.right() - font.width(value), r.y, value, font, t.ink),
                _ => c.truncate(r, value, font, t.ink),
            });
        }
    }
}
