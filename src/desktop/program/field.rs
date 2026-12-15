use super::View;
use crate::{
    compat::broker::window::{Control, Edit},
    fixed::Text,
    ui::{Font, Rect},
};

const FACE: Font = Font::Text;
const MASK: char = '•';

pub(super) struct State {
    pub focused: bool,
    pub hot: bool,
    pub disabled: bool,
}

struct Line {
    value: Text<384>,
    x: i32,
    caret: i32,
    anchor: i32,
}

impl Line {
    fn new(text: &str, caret: usize, anchor: usize, style: u32, masked: bool, r: Rect) -> Self {
        let mut value = Text::new();
        let mut positions = [0; 2];
        for (byte, ch) in text.char_indices() {
            value.push(if masked { MASK } else { ch });
            if byte < caret {
                positions[0] = value.len();
            }
            if byte < anchor {
                positions[1] = value.len();
            }
        }
        let visible = value.as_str();
        let [caret, anchor] = positions.map(|i| FACE.width(&visible[..i]));
        let width = (r.w - 16).max(0);
        let spare = width - FACE.width(visible);
        let offset = if spare < 0 {
            (width - caret).min(0)
        } else {
            match style & 3 {
                1 => spare / 2,
                2 => spare,
                _ => 0,
            }
        };
        let x = r.x + 8 + offset;
        Self {
            value,
            x,
            caret: x + caret,
            anchor: x + anchor,
        }
    }

    fn from_control(control: &Control, edit: Edit, r: Rect) -> Self {
        Self::new(
            control.text.as_str(),
            edit.caret,
            edit.anchor,
            control.style,
            control.masked(),
            r,
        )
    }

    fn hit(&self, text: &str, x: i32) -> usize {
        let value = self.value.as_str();
        let at = FACE.caret_at(value, x - self.x);
        let count = value[..at].chars().count();
        text.char_indices()
            .nth(count)
            .map_or(text.len(), |(i, _)| i)
    }
}

pub(super) fn position(control: &Control, edit: Edit, r: Rect, x: i32) -> usize {
    Line::from_control(control, edit, r).hit(control.text.as_str(), x)
}

pub(super) fn draw(v: &mut View<'_, '_>, r: Rect, control: &Control, edit: Edit, state: State) {
    let t = v.theme;
    let edge = if state.focused {
        t.accent
    } else if state.hot {
        t.muted
    } else {
        t.line
    };
    let fg = if state.disabled { t.muted } else { t.ink };
    let radius = 6.min(r.w / 2).min(r.h / 2);
    v.c.border(r, radius, edge, t.control);
    if r.w <= 12 || r.h <= 4 {
        return;
    }
    let line = Line::from_control(control, edit, r);
    let y = r.y + (r.h - FACE.size()) / 2 - 2;
    v.c.clipped(Rect::new(r.x + 5, r.y + 2, r.w - 10, r.h - 4), |c| {
        if state.focused && line.caret != line.anchor {
            c.fill(
                Rect::new(
                    line.caret.min(line.anchor),
                    y - 1,
                    (line.caret - line.anchor).abs(),
                    FACE.size() + 6,
                ),
                t.selection,
            );
        }
        c.text(line.x, y, line.value.as_str(), FACE, fg);
        if state.focused {
            c.fill(Rect::new(line.caret, y, 1, FACE.size() + 4), t.accent);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_cursor_and_pointer_round_trip_without_exposing_text() {
        let text = "aé🐾Z";
        let r = Rect::new(5, 2, 220, 28);
        for at in [0, 1, 3, 7, 8] {
            let line = Line::new(text, at, 0, 2, true, r);
            assert_eq!(line.value.as_str(), "••••");
            assert_eq!(line.hit(text, line.caret), at);
        }
    }

    #[test]
    fn long_fields_keep_the_insertion_point_in_view() {
        let r = Rect::new(8, 0, 67, 30);
        let text = "Choose a destination";
        let line = Line::new(text, text.len(), 0, 0, false, r);
        assert!(line.x < r.x);
        assert_eq!(line.caret, r.right() - 8);
        assert_eq!(line.hit(text, line.caret), text.len());
    }
}
