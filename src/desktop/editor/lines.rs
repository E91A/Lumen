use crate::ui::Font;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    pub start: usize,
    pub text: &'a str,
    pub hard_end: bool,
}

impl Line<'_> {
    pub fn end(self) -> usize {
        self.start + self.text.len()
    }

    pub fn contains(self, byte: usize) -> bool {
        byte >= self.start && (byte < self.end() || byte == self.end() && self.hard_end)
    }
}

pub struct Lines<'a> {
    s: &'a str,
    offset: usize,
    width: i32,
    font: Font,
}

impl<'a> Lines<'a> {
    pub fn new(s: &'a str, width: i32, font: Font) -> Self {
        Self {
            s,
            offset: 0,
            width,
            font,
        }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let start = self.offset;
        let remaining = self.s.get(start..)?;
        let end = remaining.find('\n').unwrap_or(remaining.len());
        let line = &remaining[..end];
        let fit = self.font.fit(line, self.width);
        let hard_end = fit == end;
        let n = if hard_end {
            end
        } else if fit == 0 {
            line.chars().next()?.len_utf8()
        } else {
            line[..fit].rfind(' ').map(|i| i + 1).unwrap_or(fit)
        };
        self.offset += n + usize::from(hard_end);
        Some(Line {
            start,
            text: &line[..n],
            hard_end,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_lines_and_long_words_have_one_caret_per_boundary() {
        let text = "a\n\nélève has many words\n";
        for w in [1, 28, 40, 1200] {
            let lines = Lines::new(text, w, Font::Text).collect::<std::vec::Vec<_>>();
            assert_eq!(lines.last().unwrap().text, "");
            for i in 0..=text.len() {
                if text.is_char_boundary(i) {
                    assert_eq!(lines.iter().filter(|l| l.contains(i)).count(), 1);
                }
            }
        }
    }
}
