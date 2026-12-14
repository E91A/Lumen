use super::{Rect, Surface};

const HISTORY: usize = 8;

#[derive(Default)]
pub struct Changes([Option<Rect>; HISTORY]);

impl Surface {
    pub(super) fn changed(&mut self, area: Option<Rect>) {
        self.changes.0[self.revision as usize % HISTORY] = area;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn changes_since(&self, last: u64) -> Option<Rect> {
        let delta = self.revision.wrapping_sub(last);
        if delta > HISTORY as u64 {
            return None;
        }
        let mut bounds = Rect::default();
        for n in 0..delta {
            bounds = bounds.union(self.changes.0[last.wrapping_add(n) as usize % HISTORY]?);
        }
        Some(bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_cover_every_control_and_fall_back_on_overrun_or_title() {
        let mut surface = Surface {
            revision: u64::MAX - 1,
            ..Default::default()
        };
        let before = surface.revision;
        let a = Rect::new(0, 5, 80, 40);
        let b = Rect::new(45, 28, 140, 21);
        surface.changed(Some(a));
        surface.changed(Some(b));
        assert_eq!(surface.changes_since(before), Some(a.union(b)));
        assert_eq!(surface.changes_since(u64::MAX), Some(b));
        surface.changed(None);
        assert!(surface.changes_since(before).is_none());
        let next = surface.revision;
        for _ in 0..HISTORY {
            surface.changed(Some(a));
        }
        assert_eq!(surface.changes_since(next), Some(a));
        surface.changed(Some(a));
        assert!(surface.changes_since(next).is_none());
    }
}
