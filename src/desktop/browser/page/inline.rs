use super::{Font, Line};

const HEIGHT: i32 = 23;

pub(super) struct Paragraph {
    left: i32,
    width: i32,
    active: bool,
    linked: bool,
}

impl Paragraph {
    pub fn new(width: i32) -> Self {
        Self {
            left: 0,
            width: (width - 8).max(1),
            active: false,
            linked: false,
        }
    }

    pub fn finish(&mut self, top: &mut i32) {
        if self.active {
            *top += HEIGHT + if self.linked { 7 } else { 9 };
            self.left = 0;
            self.active = false;
        }
    }

    pub fn add<'a>(
        &mut self,
        top: &mut i32,
        mut text: &'a str,
        target: Option<usize>,
        line: &mut impl FnMut(Line<'a>),
    ) {
        let font = Font::Text;
        while !text.is_empty() {
            let clean = text.trim_start();
            if clean.is_empty() {
                return;
            }
            if self.left > 0 && text.len() != clean.len() {
                self.left += font.width(" ");
            }
            text = clean;
            let fit = font.fit(text, self.width - self.left);
            let take = if fit == text.len() {
                fit
            } else if let Some(space) = text[..fit].rfind(' ') {
                space
            } else if self.left > 0 {
                self.left = 0;
                *top += HEIGHT;
                continue;
            } else if fit == 0 {
                text.chars().next().unwrap().len_utf8()
            } else {
                fit
            };
            let part = &text[..take];
            line(Line {
                top: *top,
                left: self.left,
                text: part,
                font,
                target,
                height: HEIGHT,
            });
            self.linked = !self.active && target.is_some();
            self.active = true;
            self.left += font.width(part);
            text = &text[take..];
            if !text.trim_start().is_empty() {
                self.left = 0;
                *top += HEIGHT;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Document;
    use super::*;
    use std::vec::Vec;

    #[test]
    fn inline_destinations_keep_word_spaces_and_punctuation() {
        let doc = Document(
            "H\tTest\nP\tOpen\nA\thttps://example.org/\t guide\nI\t,\nI\t then return.\nP\tNext",
        );
        let mut lines = Vec::new();
        doc.layout(840, |l| lines.push(l));
        assert_eq!(lines[2].top, lines[1].top);
        assert_eq!(
            lines[2].left,
            Font::Text.width("Open") + Font::Text.width(" ")
        );
        assert_eq!(lines[2].text, "guide");
        assert_eq!(lines[2].target, Some(2));
        assert_eq!(lines[3].left, lines[2].left + Font::Text.width("guide"));
        assert_eq!(lines[3].top, lines[1].top);
        assert_eq!(lines[4].top, lines[1].top);
        assert!(lines[5].top > lines[1].top);
        assert_eq!(doc.cycle(840, None, false).unwrap().0, 2);
        assert_eq!(doc.link(2), Some("https://example.org/"));
    }

    #[test]
    fn wraps_long_anchors_on_utf8_boundaries_with_one_tab_stop() {
        let doc=Document("P\tWorld\nA\thttps://example.org/\t 世界 édition de décembre\nI\t!\nA\tfile:///tmp/no\t bad");
        let mut rows = Vec::new();
        let size = doc.layout(70, |l| {
            if l.target.is_some() {
                rows.push(l);
            }
        });
        assert!(rows.len() > 1 && rows.iter().all(|l| l.target == Some(1)));
        assert!(rows.iter().all(|l| l.left + l.font.width(l.text) <= 62));
        let (index, top, height, full) = doc.cycle(70, None, true).unwrap();
        assert_eq!((index, full), (1, size));
        assert_eq!(top, rows[0].top);
        assert_eq!(height, rows.last().unwrap().top - top + HEIGHT);
        assert_eq!(doc.link(3), None);
    }
}
