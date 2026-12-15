use super::{Browser, Text, Web};
use crate::{
    desktop::view::{Action, View},
    ui::{Font, Rect, Symbol},
};

const ROW: i32 = 22;

#[derive(Default)]
struct Rule {
    label: Text<56>,
    count: u16,
}

#[derive(Default)]
pub(super) struct Summary {
    pub total: u16,
    rules: [Rule; 3],
}

impl Summary {
    pub fn new<'a>(total: u16, rules: impl Iterator<Item = (&'a str, u16)>) -> Self {
        let mut summary = Self {
            total,
            ..Self::default()
        };
        let mut remaining = total;
        for (row, (label, count)) in summary.rules.iter_mut().zip(rules) {
            if label.is_empty() || count == 0 || count > remaining {
                break;
            }
            row.label = Text::from_str_lossy(label);
            row.count = count;
            remaining -= count;
        }
        summary
    }

    pub fn visible(&self, room: i32) -> Rows<'_> {
        let slots = (room.max(0) / ROW) as usize;
        let mut remaining = self.total;
        let mut length = 0;
        for item in self.rules.iter().take(slots) {
            if item.count == 0 || (length + 1 == slots && item.count < remaining) {
                break;
            }
            remaining -= item.count;
            length += 1;
        }
        Rows {
            items: &self.rules[..length],
            other: if slots == 0 { 0 } else { remaining },
        }
    }
}

pub(super) struct Rows<'a> {
    items: &'a [Rule],
    other: u16,
}

impl Rows<'_> {
    pub fn height(&self) -> i32 {
        (self.items.len() as i32 + i32::from(self.other != 0)) * ROW
    }

    pub fn draw(&self, v: &mut View<'_, '_>, panel: Rect) {
        let t = v.theme;
        let mut row = panel.at(47, 86, 280, ROW);
        let mut draw = |label: &str, count: u16| {
            let times = crate::text!(12, "× {}", count);
            let width = Font::SmallBold.width(times.as_str());
            v.c.truncate(
                row.at(0, 0, row.w - width - 10, ROW),
                label,
                Font::Body,
                t.body,
            );
            v.c.label(
                row.at(row.w - width, 0, width, ROW),
                times.as_str(),
                Font::SmallBold,
                t.muted,
            );
            row = row.move_by(0, ROW);
        };
        for rule in self.items {
            draw(rule.label.as_str(), rule.count);
        }
        if self.other != 0 {
            draw("Other requests", self.other);
        }
    }
}

impl Browser {
    pub(super) fn denied(&self, v: &mut View<'_, '_>, bounds: Rect) {
        let t = v.theme;
        let width = bounds.w.min(440);
        let y = ((bounds.h - 154) / 3).clamp(0, 76);
        let block = bounds.at((bounds.w - width) / 2, y, width, 154);
        v.c.symbol(Symbol::Shield, block.at(0, 0, 30, 34), 28, t.good);
        v.c.truncate(
            block.at(41, 0, width - 41, 34),
            "Tracking request blocked",
            Font::Title,
            t.ink,
        );
        v.c.truncate(
            block.at(0, 47, width, 22),
            "This address matches a rule in Lumen’s tracking filter.",
            Font::Text,
            t.body,
        );
        let rule = &self.trackers.rules[0];
        if rule.count > 0 {
            v.c.truncate(
                block.at(0, 73, width, 22),
                rule.label.as_str(),
                Font::Strong,
                t.ink,
            );
        }
        let (label, action) = if self.position > 0 {
            ("Go back", Web::Back)
        } else {
            ("Start page", Web::Home)
        };
        v.button(block.at(0, 116, 116, 34), label, Action::Web(action), true);
        v.button(
            block.at(126, 116, 136, 34),
            "Privacy details",
            Action::Web(Web::Site),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_and_full_panels_account_for_every_block() {
        let report = Summary::new(15, [("alpha", 2), ("beta", 4), ("gamma", 7)].into_iter());
        for (room, n, other) in [
            (0, 0, 0),
            (21, 0, 0),
            (22, 0, 15),
            (65, 1, 13),
            (66, 2, 9),
            (88, 3, 2),
            (1000, 3, 2),
        ] {
            let rows = report.visible(room);
            assert!(rows.height() <= room);
            assert_eq!(rows.items.len(), n);
            assert_eq!(rows.other, other);
        }
        let report = Summary::new(1, [("pixel.gif", 1)].into_iter());
        let rows = report.visible(22);
        assert_eq!(rows.height(), 22);
        assert_eq!(rows.items[0].label.as_str(), "pixel.gif");
        assert_eq!(rows.other, 0);
    }
}
