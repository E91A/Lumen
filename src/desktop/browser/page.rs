use super::super::editor::lines::Lines;
use crate::ui::Font;
mod inline;

pub const HOME: &str = "lumen://home";
pub const START: &str = concat!(
    "H\tFavorites\n",
    "L\tlumen://convert\tUnit converter\n",
    "L\tlumen://shortcuts\tBrowser shortcuts\n",
    "L\tlumen://privacy\tWeb access"
);
const SHORTCUTS: &str = include_str!("../../../assets/pages/shortcuts.txt");
const PRIVACY: &str = include_str!("../../../assets/pages/privacy.txt");
const READER: &str = include_str!("../../../assets/pages/reader.txt");

pub fn local(url: &str, native: bool) -> Option<&'static str> {
    match url {
        HOME => Some(START),
        "lumen://shortcuts" => Some(SHORTCUTS),
        "lumen://privacy" => Some(if native { PRIVACY } else { READER }),
        _ => None,
    }
}

fn valid_link(url: &str) -> bool {
    url.len() <= 480
        && url.bytes().all(|b| b.is_ascii_graphic())
        && (url.starts_with("https://")
            || matches!(
                url,
                HOME | "lumen://convert" | "lumen://privacy" | "lumen://shortcuts"
            ))
}

pub struct Document<'a>(pub &'a str);

pub struct Line<'a> {
    pub top: i32,
    pub left: i32,
    pub text: &'a str,
    pub font: Font,
    pub target: Option<usize>,
    pub height: i32,
}

fn destination(s: &str) -> Option<(&str, &str)> {
    let line = s.strip_prefix("L\t").or_else(|| s.strip_prefix("A\t"))?;
    line.split_once('\t')
}

impl<'a> Document<'a> {
    pub fn link(&self, index: usize) -> Option<&'a str> {
        let (url, _) = destination(self.0.lines().nth(index)?)?;
        valid_link(url).then_some(url)
    }

    pub fn cycle(
        &self,
        width: i32,
        current: Option<usize>,
        reverse: bool,
    ) -> Option<(usize, i32, i32, i32)> {
        let mut first = None;
        let mut last = None;
        let mut before = None;
        let mut after = None;
        for (i, s) in self.0.lines().enumerate() {
            let Some((url, title)) = destination(s) else {
                continue;
            };
            if !valid_link(url) || title.trim().is_empty() {
                continue;
            }
            first.get_or_insert(i);
            last = Some(i);
            if current.is_some_and(|c| i < c) {
                before = Some(i);
            }
            if after.is_none() && current.is_some_and(|c| i > c) {
                after = Some(i);
            }
        }
        let next = if reverse {
            before.or(last)
        } else {
            after.or(first)
        }?;
        let (mut y, mut end) = (i32::MAX, 0);
        let height = self.layout(width, |line| {
            if line.target == Some(next) {
                y = y.min(line.top);
                end = line.top + line.height;
            }
        });
        (end > y).then(|| (next, y, end - y, height))
    }

    pub fn height(&self, width: i32) -> i32 {
        self.layout(width, |_| {})
    }

    pub fn layout(&self, width: i32, mut line: impl FnMut(Line<'a>)) -> i32 {
        let mut top = 4;
        let results = self.0.lines().any(|s| s.starts_with("D\t"));
        let mut inline = inline::Paragraph::new(width);
        for (i, record) in self.0.lines().enumerate() {
            let Some((kind, value)) = record.split_once('\t') else {
                continue;
            };
            if !matches!(kind, "I" | "A") {
                inline.finish(&mut top);
            }
            if !results && matches!(kind, "P" | "I" | "L" | "A") {
                let (s, target) = if matches!(kind, "L" | "A") {
                    let Some((url, title)) = destination(record) else {
                        continue;
                    };
                    (title, valid_link(url).then_some(i))
                } else {
                    (value, None)
                };
                inline.add(&mut top, s, target, &mut line);
                continue;
            }
            let (s, font, link, h, space) = match kind {
                "H" => {
                    if i != 0 {
                        top += 13;
                    }
                    (
                        value,
                        if i == 0 { Font::Large } else { Font::Heading },
                        None,
                        30,
                        9,
                    )
                }
                "P" => (value, Font::Text, None, 23, if results { 19 } else { 9 }),
                "D" => (value, Font::Small, None, 20, 3),
                "L" => {
                    let Some((_, label)) = value.split_once('\t') else {
                        continue;
                    };
                    if results {
                        (label, Font::Medium, Some(i), 24, 0)
                    } else {
                        (label, Font::Text, Some(i), 24, 6)
                    }
                }
                _ => continue,
            };
            for part in Lines::new(s, width - 8, font) {
                line(Line {
                    top,
                    left: 0,
                    text: part.text,
                    font,
                    target: link,
                    height: h,
                });
                top += h;
            }
            top += space;
        }
        inline.finish(&mut top);
        top + 12
    }
}
