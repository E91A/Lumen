use super::{paragraph, Editor, Lines, ROW};
use crate::{
    input::Key,
    profile::Profile,
    ui::{Damage, Font, Rect},
};

impl Editor {
    pub(in crate::desktop) fn status_area(&self, area: Rect) -> Rect {
        area.at(20, area.h - 37, 126, 34)
    }

    pub(in crate::desktop) fn update(
        &mut self,
        profile: &mut Profile,
        key: Key,
        area: Rect,
        damage: &mut Damage,
    ) -> bool {
        let old = *self;
        let previous = profile.notes()[old.id];
        let first = old.first_line(area, profile);
        let changed = self.key(profile, key, area);
        let now = &profile.notes()[self.id];
        if old.title && self.title && !old.replace_title && !self.replace_title {
            let title = area.at(26, 16, area.w - 155, 46);
            let font = Font::Large;
            let a = previous.title.as_str();
            let b = now.title.as_str();
            let left = font.suffix(&a[..old.caret], title.w - 12);
            let right = font.suffix(&b[..self.caret], title.w - 12);
            damage.add(
                font.edit_bounds(
                    &a[left..],
                    &b[right..],
                    Some(old.caret - left),
                    Some(self.caret - right),
                )
                .move_by(title.x + 3, title.y + 8)
                .intersect(title),
            );
        } else if old.title || self.title {
            damage.add(area.at(19, 9, area.w - 138, 60));
        }
        if !old.title || !self.title {
            let r = paragraph(area);
            let visible = (r.h / ROW) as usize;
            let after = self.first_line(area, profile);
            let mut a = Lines::new(previous.body.as_str(), r.w, Font::Text).skip(first);
            let mut b = Lines::new(now.body.as_str(), r.w, Font::Text).skip(after);
            for row in 0..visible {
                let left = a.next();
                let right = b.next();
                if left.is_none() && right.is_none() {
                    break;
                }
                let before = left
                    .filter(|l| !old.title && l.contains(old.caret))
                    .map(|l| old.caret - l.start);
                let current = right
                    .filter(|l| !self.title && l.contains(self.caret))
                    .map(|l| self.caret - l.start);
                let line = Font::Text.edit_bounds(
                    left.map_or("", |l| l.text),
                    right.map_or("", |l| l.text),
                    before,
                    current,
                );
                damage.add(line.move_by(r.x, r.y + row as i32 * ROW));
            }
        }
        if changed && !self.title {
            damage.add(area.at(area.w - 202, area.h - 37, 182, 34));
        }
        changed
    }
}
