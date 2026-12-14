use super::view::{Action, View};
use crate::{
    fixed::Text,
    text,
    ui::{Font, Rect},
};

const SCALE: i64 = 1_000_000;
const KEYS: [char; 20] = [
    'C', '±', '%', '÷', '7', '8', '9', '×', '4', '5', '6', '−', '1', '2', '3', '+', '0', '.', '←',
    '=',
];

#[derive(Default)]
pub struct Calculator {
    input: Text<32>,
    left: i64,
    op: Option<char>,
    replace: bool,
    failed: bool,
}

fn format_value(n: i64) -> Text<32> {
    let x = n.unsigned_abs();
    let mut s = text!(
        32,
        "{}{}.{:06}",
        if n < 0 { "-" } else { "" },
        x / 1000000,
        x % 1000000
    );
    while s.as_str().ends_with('0') {
        s.pop();
    }
    if s.as_str().ends_with('.') {
        s.pop();
    }
    s
}

fn value(s: &str) -> Option<i64> {
    let mut place = 0;
    let mut n = 0i128;
    let mut frac = false;
    for b in s.trim_start_matches('-').bytes() {
        if b == b'.' {
            frac = true;
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        if frac {
            place += 1;
        }
        if place > 6 {
            return None;
        }
        n = n.checked_mul(10)?.checked_add((b - b'0') as i128)?;
    }
    let signed = if s.starts_with('-') { -n } else { n };
    i64::try_from(signed.checked_mul(10i128.pow(6 - place))?).ok()
}

fn apply(a: i64, b: i64, op: char) -> Option<i64> {
    let (a, b, unit) = (a as i128, b as i128, SCALE as i128);
    i64::try_from(match op {
        '+' => a + b,
        '−' => a - b,
        '×' => a * b / unit,
        '÷' => (a * unit).checked_div(b)?,
        _ => return None,
    })
    .ok()
}

impl Calculator {
    pub fn press(&mut self, c: char) {
        if c == 'C' || self.failed {
            *self = Self::default();
        }
        let c = match c {
            '/' => '÷',
            '*' => '×',
            '-' => '−',
            ',' => '.',
            other => other,
        };
        match c {
            '0'..='9' | '.' => {
                if self.replace {
                    self.input.clear();
                    self.replace = false;
                }
                if self.input.len() >= 16 {
                    return;
                }
                if let Some((_, fraction)) = self.input.as_str().split_once('.') {
                    if c == '.' || fraction.len() >= 6 {
                        return;
                    }
                }
                if c == '.' && self.input.is_empty() {
                    self.input.push('0');
                }
                if self.input.as_str() == "0" && c != '.' {
                    self.input.clear();
                }
                self.input.push(c);
            }
            '←' => {
                self.input.pop();
                self.replace = false;
            }
            '+' | '−' | '×' | '÷' | '=' | '±' | '%' => {
                let Some(mut n) = value(self.input.as_str()) else {
                    self.failed = true;
                    return;
                };
                if c == '±' || c == '%' {
                    let result = if c == '±' {
                        n.checked_neg()
                    } else {
                        Some(n / 100)
                    };
                    if let Some(v) = result {
                        self.input = format_value(v);
                    } else {
                        self.failed = true;
                    }
                    return;
                }
                if let Some(op) = self.op {
                    if self.replace && c != '=' {
                        self.op = Some(c);
                        return;
                    }
                    let Some(v) = apply(self.left, n, op) else {
                        self.failed = true;
                        return;
                    };
                    n = v;
                }
                self.left = n;
                self.input = format_value(n);
                self.op = (c != '=').then_some(c);
                self.replace = true;
            }
            _ => (),
        }
    }

    pub fn draw(&self, v: &mut View<'_, '_>, area: Rect) {
        let t = v.theme;
        let area = area.inset(18);
        let line = if self.failed {
            "Error"
        } else if self.input.is_empty() {
            "0"
        } else {
            self.input.as_str()
        };
        if let Some(op) = self.op {
            let last = text!(48, "{} {}", format_value(self.left), op);
            v.c.text(
                area.right() - Font::Body.width(last.as_str()) - 5,
                area.y,
                last.as_str(),
                Font::Body,
                t.muted,
            );
        }
        let font = if Font::Hero.width(line) > area.w - 10 {
            Font::Large
        } else {
            Font::Hero
        };
        v.c.text(
            area.right() - font.width(line) - 5,
            area.y + 25,
            line,
            font,
            t.ink,
        );
        let (w, h) = ((area.w + 8) / 4, (area.h - 72) / 5);
        for (i, key) in KEYS.iter().copied().enumerate() {
            let r = area.at(i as i32 % 4 * w, 80 + (i / 4) as i32 * h, w - 8, h - 8);
            let hot = v.bind(r, Action::Calc(key));
            let (bg, fg) = if key == '=' {
                (crate::ui::theme::ORANGE, crate::ui::theme::INK)
            } else if i % 4 == 3 {
                (t.selection, t.accent)
            } else {
                (t.control, t.body)
            };
            v.c.round(
                r,
                11,
                if hot {
                    crate::ui::blend(bg, t.accent, 35)
                } else {
                    bg
                },
            );
            v.c.label(r, text!(8, "{}", key).as_str(), Font::Title, fg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_precision_errors_and_recovery() {
        let mut c = Calculator::default();
        for ch in "0.1+0.2=".chars() {
            c.press(ch);
        }
        assert_eq!(c.input.as_str(), "0.3");
        for ch in "/0=".chars() {
            c.press(ch);
        }
        assert!(c.failed);
        for ch in "7*6=".chars() {
            c.press(ch);
        }
        assert_eq!(c.input.as_str(), "42");
        for v in [i64::MAX, i64::MIN, 0, 1, -1, 1234567] {
            assert_eq!(value(format_value(v).as_str()), Some(v));
        }
    }
}
