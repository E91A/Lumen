use super::{font, Bounds, Builder, Item, Node, Span};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Field {
    multiline: bool,
    placeholder: bool,
    anchor: Option<u16>,
    caret: Option<u16>,
}

#[derive(Clone, Copy)]
struct Line<'a> {
    label: &'a str,
    start: usize,
    #[cfg(test)]
    end: usize,
}

fn lines<'a>(s: &'a Span, width: i32, multiple: bool) -> impl Iterator<Item = Line<'a>> {
    let mut input = Some(s.text.as_str());
    let mut start = 0;
    core::iter::from_fn(move || {
        let text = input.take()?;
        let (mut advance, mut units) = (0, 0);
        let mut bytes = text.len();
        let mut skip = 0;
        for (i, c) in text.char_indices() {
            advance += font::advance(s.font, c);
            if c == '\n' || multiple && i > 0 && advance > width * 64 {
                bytes = i;
                skip = usize::from(c == '\n');
                input = Some(&text[bytes + skip..]);
                break;
            }
            units += c.len_utf16();
        }
        let line = Line {
            label: &text[..bytes],
            start,
            #[cfg(test)]
            end: start + units,
        };
        start += units + skip;
        Some(line)
    })
}

fn pixels(x: i32) -> i32 {
    (x + 32) / 64
}

impl<'a> Line<'a> {
    fn before(self, index: usize, font: u8) -> i32 {
        if index <= self.start {
            return 0;
        }
        let (mut n, mut x) = (self.start, 0);
        for c in self.label.chars() {
            if n >= index {
                break;
            }
            x += font::advance(font, c);
            n += c.len_utf16();
        }
        x
    }

    fn crop(mut self, at: usize, font: u8, width: i32) -> Self {
        let mut before = self.before(at, font);
        let cap = (width - 2).max(0) * 64;
        while before > cap {
            let Some(c) = self.label.chars().next() else {
                break;
            };
            before -= font::advance(font, c);
            self.start += c.len_utf16();
            self.label = &self.label[c.len_utf8()..];
        }
        let mut advance = 0;
        for (i, c) in self.label.char_indices() {
            if advance >= 64 * width || i + c.len_utf8() > 4096 {
                self.label = &self.label[..i];
                break;
            }
            advance += font::advance(font, c);
        }
        self
    }
}

impl Field {
    pub fn paint(&self, out: &mut Builder, node: &Node, area: Bounds) -> Option<()> {
        if area.w < 1 || area.h < 1 || node.node == 0 {
            return Some(());
        }
        let Some(s) = node.runs.first() else {
            return Some(());
        };
        let font = s.font.min(super::font::LAST);
        let height = i32::from(node.line.clamp(10, 128))
            .max(font::size(font) + 1)
            .min(area.h);
        let slots = if self.multiline {
            (area.h / height).max(1) as usize
        } else {
            1
        };
        let caret = usize::from(self.caret.unwrap_or(0));
        let anchor = usize::from(self.anchor.unwrap_or(self.caret.unwrap_or(0)));
        let current = if self.multiline && self.caret.is_some() {
            lines(s, area.w, true)
                .take_while(|line| line.start <= caret)
                .count()
                .saturating_sub(1)
        } else {
            0
        };
        let top = (current + 1).saturating_sub(slots);
        let offset = if self.multiline {
            0
        } else {
            (area.h - height) / 2
        };
        for (n, line) in lines(s, area.w, self.multiline)
            .skip(top)
            .take(slots)
            .enumerate()
        {
            let y = area.y + offset + n as i32 * height;
            if !(-8192..=119800).contains(&y) || !(-8192..=8192).contains(&area.x) {
                continue;
            }
            let active = self.caret.is_some() && current == n + top;
            let at = if active { caret } else { line.start };
            let span = line.crop(at, font, area.w);
            let measure = |at| pixels(span.before(at, font)).min(area.w);
            let mut bounds = Bounds {
                x: area.x,
                y,
                w: area.w,
                h: height,
            };
            if self.caret.is_some() && caret != anchor && !self.placeholder {
                let a = measure(caret.min(anchor));
                let b = measure(caret.max(anchor));
                if b > a && area.x + a <= 8192 {
                    out.push(Item::Box {
                        area: Bounds {
                            x: area.x + a,
                            w: b - a,
                            ..bounds
                        },
                        color: 0x665694ef,
                        radius: 1,
                    })?;
                }
            }
            if self.placeholder {
                if !span.label.is_empty() {
                    out.push(Item::Text {
                        area: bounds,
                        font,
                        spacing: 0,
                        color: s.color,
                        label: span.label,
                    })?;
                }
            } else {
                out.push(Item::Field {
                    area: bounds,
                    font,
                    color: s.color,
                    node: node.node,
                    start: span.start.try_into().ok()?,
                    label: span.label,
                })?;
            }
            if active && caret == anchor {
                bounds.x += measure(caret).min(area.w - 1);
                bounds.w = 1;
                if bounds.x <= 8192 {
                    let ink = if self.placeholder {
                        0xff4286e0
                    } else {
                        s.color
                    };
                    out.push(Item::Box {
                        area: bounds,
                        color: ink,
                        radius: 0,
                    })?;
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    #[test]
    fn clips_on_glyph_edges_and_retains_logical_offsets() {
        let span = Span {
            text: String::from("12é🪴finish"),
            font: 5,
            ..Span::default()
        };
        let line = lines(&span, 20, false).next().unwrap();
        assert_eq!(line.end, 11);
        assert!(line.crop(11, 5, 20).start >= 7);
        let sliced = line.crop(5, 5, 9);
        assert!(matches!(sliced.start, 3 | 5));
        assert!(sliced.label.is_char_boundary(0));
    }

    #[test]
    fn explicit_lines_keep_empty_rows_and_utf16_positions() {
        let span = Span {
            text: String::from("☀️\n\nabc\n"),
            font: 5,
            ..Span::default()
        };
        let offsets: alloc::vec::Vec<_> =
            lines(&span, 480, true).map(|l| (l.start, l.end)).collect();
        assert_eq!(offsets, [(0, 2), (3, 3), (4, 7), (8, 8)]);
    }
}
