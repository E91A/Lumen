mod damage;
pub(super) mod lines;

use self::lines::Lines;
use super::{
    view::{Action, View},
    Context,
};
use crate::{
    input::Key,
    profile::Profile,
    text,
    ui::{Font, Point, Rect, Symbol},
};

const ROW: i32 = 23;

#[derive(Default, Clone, Copy)]
pub struct Editor {
    pub id: usize,
    pub title: bool,
    replace_title: bool,
    caret: usize,
}

fn paragraph(area: Rect) -> Rect {
    Rect::new(area.x + 27, area.y + 89, area.w - 54, area.h - 127)
}

impl Editor {
    pub fn open(&mut self, id: usize, p: &Profile, new: bool) {
        self.id = id.min(p.notes().len() - 1);
        self.title = new;
        self.replace_title = new;
        self.caret = if new {
            p.notes()[self.id].title.len()
        } else {
            0
        };
    }

    pub fn edit_title(&mut self, p: &Profile) {
        self.title = true;
        self.replace_title = false;
        self.caret = p.notes()[self.id].title.len();
    }

    fn first_line(&self, area: Rect, p: &Profile) -> usize {
        let r = paragraph(area);
        let body = p.notes()[self.id].body.as_str();
        let line = Lines::new(body, r.w, Font::Text)
            .position(|l| l.contains(self.caret))
            .unwrap_or(0);
        if self.title {
            0
        } else {
            (line + 1).saturating_sub((r.h / ROW) as usize)
        }
    }

    pub fn click(&mut self, area: Rect, p: &Profile, point: Point) {
        let first = self.first_line(area, p);
        let r = paragraph(area);
        self.title = false;
        self.replace_title = false;
        let row = (point.y - r.y).max(0) / ROW;
        let body = p.notes()[self.id].body.as_str();
        self.caret = Lines::new(body, r.w, Font::Text)
            .nth(first + row as usize)
            .map(|l| l.start + Font::Text.fit(l.text, point.x - r.x + 3))
            .unwrap_or(body.len());
    }

    pub fn key(&mut self, p: &mut Profile, key: Key, area: Rect) -> bool {
        if self.title && matches!(key, Key::Enter | Key::Tab | Key::Down) {
            self.title = false;
            self.replace_title = false;
            self.caret = 0;
            return false;
        }
        let Some(note) = p.edit(self.id) else {
            return false;
        };
        if self.title {
            let selected = core::mem::take(&mut self.replace_title);
            if selected && matches!(key, Key::Char(_) | Key::Delete | Key::Backspace) {
                note.title.clear();
                self.caret = 0;
                if key != Key::Delete && key != Key::Backspace {
                    return edit(&mut note.title, &mut self.caret, key, false);
                }
                return true;
            }
            if selected && key == Key::Left {
                self.caret = 0;
                return false;
            }
            return edit(&mut note.title, &mut self.caret, key, false);
        }
        let body = note.body.as_str();
        let rect = paragraph(area);
        if matches!(
            key,
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End
        ) {
            let lines = || Lines::new(body, rect.w, Font::Text);
            if let Some((i, current)) = lines().enumerate().find(|(_, l)| l.contains(self.caret)) {
                let x = Font::Text.width(&body[current.start..self.caret]);
                let delta = match key {
                    Key::Up => -1,
                    Key::Down => 1,
                    Key::PageUp => -rect.h / ROW,
                    Key::PageDown => rect.h / ROW,
                    _ => 0,
                };
                let target = (i as i32 + delta).max(0) as usize;
                self.caret = match key {
                    Key::Home => current.start,
                    Key::End => current.end(),
                    _ => lines()
                        .nth(target)
                        .map(|l| l.start + Font::Text.fit(l.text, x))
                        .unwrap_or(body.len()),
                };
            }
            return false;
        }
        edit(&mut note.body, &mut self.caret, key, true)
    }

    pub fn draw(
        &self,
        v: &mut View<'_, '_>,
        area: Rect,
        p: &Profile,
        ctx: &Context<'_>,
        dirty: bool,
    ) {
        let t = v.theme;
        let note = &p.notes()[self.id];
        let title = area.at(26, 16, area.w - 155, 46);
        if v.bind(title, Action::EditTitle) {
            v.c.round(title, 8, t.control);
        }
        let label = note.title.as_str();
        if self.title {
            let start = Font::Large.suffix(&label[..self.caret], title.w - 12);
            if self.replace_title {
                v.c.round(
                    title.at(0, 5, Font::Large.width(label) + 8, 34),
                    4,
                    t.selection,
                );
            }
            v.c.clipped(title, |c| {
                c.text(
                    title.x + 3,
                    title.y + 8,
                    &label[start..],
                    Font::Large,
                    t.ink,
                )
            });
            let x = Font::Large.width(&label[start..self.caret]);
            v.c.fill(title.at(4 + x, 10, 2, 25), t.accent);
        } else {
            v.c.truncate(
                title,
                if label.is_empty() { "Untitled" } else { label },
                Font::Large,
                t.ink,
            );
        }
        if p.notes().len() > 1 {
            v.tool(
                area.at(area.w - 110, 20, 35, 34),
                Action::Delete,
                Symbol::Trash,
                18,
                false,
            );
        }
        v.tool(
            area.at(area.w - 66, 20, 35, 34),
            Action::Save,
            Symbol::Save,
            18,
            false,
        );
        v.c.fill(area.at(26, 70, area.w - 52, 1), t.line);
        let r = paragraph(area);
        v.bind(r, Action::EditBody);
        let body = note.body.as_str();
        if v.c.visible(r.inset(-6)) {
            let start = self.first_line(area, p);
            for (idx, line) in Lines::new(body, r.w, Font::Text)
                .skip(start)
                .take((r.h / ROW) as usize)
                .enumerate()
            {
                let y = r.y + idx as i32 * ROW;
                v.c.text(r.x, y, line.text, Font::Text, t.body);
                if !self.title && line.contains(self.caret) {
                    let x = r.x + Font::Text.width(&body[line.start..self.caret]);
                    v.c.fill(Rect::new(x, y - 1, 2, 20), t.accent);
                }
            }
        }
        if !v.c.visible(area.at(0, area.h - 38, area.w, 38)) {
            return;
        }
        let status = if !ctx.stats.writable {
            "Session only"
        } else if dirty {
            "Saving…"
        } else {
            "Saved locally"
        };
        v.c.text(r.x, area.bottom() - 29, status, Font::Small, t.muted);
        let words = text!(
            48,
            "{} words   ·   {} B",
            body.split_whitespace().count(),
            body.len()
        );
        v.c.text(
            r.right() - Font::Small.width(words.as_str()),
            area.bottom() - 29,
            words.as_str(),
            Font::Small,
            t.muted,
        );
    }
}

fn edit<const N: usize>(
    text: &mut crate::fixed::Text<N>,
    cursor: &mut usize,
    key: Key,
    multiline: bool,
) -> bool {
    let pos = *cursor;
    let prev = text.as_str()[..pos]
        .char_indices()
        .next_back()
        .map(|p| p.0)
        .unwrap_or(0);
    let next = text.as_str()[pos..]
        .chars()
        .next()
        .map(|c| pos + c.len_utf8())
        .unwrap_or(pos);
    match key {
        Key::Left => *cursor = prev,
        Key::Right => *cursor = next,
        Key::Home => *cursor = 0,
        Key::End => *cursor = text.len(),
        Key::Backspace if pos > 0 => {
            *cursor = prev;
            return text.remove(prev).is_some();
        }
        Key::Delete => return text.remove(pos).is_some(),
        Key::Enter if multiline && text.insert(pos, '\n') => {
            *cursor += 1;
            return true;
        }
        Key::Char(c) if !c.is_control() && text.insert(pos, c) => {
            *cursor += c.len_utf8();
            return true;
        }
        _ => (),
    }
    false
}
