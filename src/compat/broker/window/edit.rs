use super::super::{Result, WinError};
use crate::{fixed::Text, input::Key};
use core::fmt::Write;

pub const MAX_TEXT: usize = 128;
pub const MULTILINE: u32 = 0x0004;
pub const PASSWORD: u32 = 0x0020;
pub const READ_ONLY: u32 = 0x0800;
const UPPER: u32 = 0x0008;
const LOWER: u32 = 0x0010;
const NUMBER: u32 = 0x2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub anchor: usize,
    pub caret: usize,
    pub(super) modified: bool,
    pub(super) limit: usize,
    wide: bool,
}

pub(super) fn units(s: &str, wide: bool) -> usize {
    if wide {
        s.encode_utf16().count()
    } else {
        s.len()
    }
}

fn offset(s: &str, count: usize, wide: bool) -> usize {
    let mut total = 0;
    for (i, c) in s.char_indices() {
        total += if wide { c.len_utf16() } else { c.len_utf8() };
        if total > count {
            return i;
        }
    }
    s.len()
}

fn typed(c: char, style: u32) -> char {
    if style & UPPER != 0 {
        c.to_ascii_uppercase()
    } else if style & LOWER != 0 {
        c.to_ascii_lowercase()
    } else {
        c
    }
}

impl Edit {
    pub(super) fn new(wide: bool) -> Self {
        Self {
            anchor: 0,
            caret: 0,
            limit: MAX_TEXT,
            modified: false,
            wide,
        }
    }

    pub(super) fn set(&mut self, text: &mut Text<MAX_TEXT>, style: u32, value: &str) -> Result<()> {
        let mut next = Text::new();
        for c in value.chars() {
            if c.is_control() || !next.push(typed(c, style)) {
                return Err(WinError::Parameter);
            }
        }
        *text = next;
        self.collapse(0);
        self.modified = false;
        Ok(())
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub(super) fn positions(&self, text: &str) -> (u32, u32) {
        let (start, end) = self.selection();
        (
            units(&text[..start], self.wide) as u32,
            units(&text[..end], self.wide) as u32,
        )
    }

    pub(super) fn select(&mut self, text: &str, first: i32, last: i32) {
        if first < 0 {
            self.collapse(self.caret);
            return;
        }
        self.anchor = offset(text, first as usize, self.wide);
        self.caret = if last < 0 {
            text.len()
        } else {
            offset(text, last as usize, self.wide)
        };
    }

    fn collapse(&mut self, at: usize) {
        self.anchor = at;
        self.caret = at;
    }

    pub(super) fn place(&mut self, text: &str, at: usize) {
        if text.is_char_boundary(at) {
            self.collapse(at);
        }
    }

    pub(super) fn replace(&mut self, text: &mut Text<MAX_TEXT>, style: u32, insert: &str) -> bool {
        if style & READ_ONLY != 0 {
            return false;
        }
        let (start, end) = self.selection();
        let value = text.as_str();
        let mut next = Text::from_str_lossy(&value[..start]);
        for c in insert.chars() {
            if c.is_control() || !next.push(typed(c, style)) {
                return false;
            }
        }
        let caret = next.len();
        if next.write_str(&value[end..]).is_err()
            || (!insert.is_empty() && units(next.as_str(), self.wide) > self.limit)
        {
            return false;
        }
        self.collapse(caret);
        self.modified |= *text != next;
        *text = next;
        true
    }

    pub(super) fn input(&mut self, text: &mut Text<MAX_TEXT>, style: u32, key: Key, shift: bool) {
        let current = text.as_str();
        let previous = || {
            current[..self.caret]
                .char_indices()
                .next_back()
                .map_or(0, |(index, _)| index)
        };
        let next = || {
            current[self.caret..]
                .chars()
                .next()
                .map_or(current.len(), |ch| self.caret + ch.len_utf8())
        };
        let (start, end) = self.selection();
        match key {
            Key::Left | Key::Right | Key::Home | Key::End => {
                self.caret = match key {
                    Key::Home => 0,
                    Key::End => current.len(),
                    Key::Left if !shift && start != end => start,
                    Key::Right if !shift && start != end => end,
                    Key::Left => previous(),
                    _ => next(),
                };
                if !shift {
                    self.anchor = self.caret;
                }
            }
            Key::Delete | Key::Backspace if style & READ_ONLY == 0 => {
                if start == end {
                    self.anchor = if key == Key::Backspace {
                        previous()
                    } else {
                        next()
                    };
                }
                self.replace(text, style, "");
            }
            Key::Char(c) if !c.is_control() && (style & NUMBER == 0 || c.is_ascii_digit()) => {
                self.replace(text, style, c.encode_utf8(&mut [0; 4]));
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_selection_moves_over_whole_characters() {
        let mut edit = Edit::new(true);
        let mut text = Text::from_str_lossy("aé🐾b");
        edit.select(text.as_str(), 2, 4);
        assert_eq!(edit.selection(), (3, 7));
        assert_eq!(edit.positions(text.as_str()), (2, 4));
        edit.input(&mut text, 0, Key::Char('!'), false);
        assert_eq!(text.as_str(), "aé!b");
        edit.input(&mut text, 0, Key::Left, true);
        edit.input(&mut text, 0, Key::Left, true);
        assert_eq!(edit.positions(text.as_str()), (1, 3));
        edit.input(&mut text, 0, Key::Backspace, false);
        assert_eq!(text.as_str(), "ab");
        edit.input(&mut text, 0, Key::Delete, false);
        assert_eq!(text.as_str(), "a");
        edit.input(&mut text, 0, Key::Home, false);
        edit.input(&mut text, 0, Key::Backspace, false);
        assert_eq!(text.as_str(), "a");
    }

    #[test]
    fn narrow_positions_and_limits_preserve_valid_utf8() {
        let mut edit = Edit::new(false);
        let mut text = Text::from_str_lossy("éx");
        edit.select(text.as_str(), 1, 2);
        assert_eq!(edit.positions(text.as_str()), (0, 2));
        edit.place(text.as_str(), 1);
        assert_eq!(edit.positions(text.as_str()), (0, 2));
        edit.limit = 2;
        assert!(!edit.replace(&mut text, 0, "abcd"));
        assert_eq!(text.as_str(), "éx");
        assert!(edit.replace(&mut text, 0, "a"));
        assert_eq!(text.as_str(), "ax");
        edit.input(&mut text, 0, Key::Char('x'), false);
        assert_eq!(text.as_str(), "ax");
        assert!(edit.modified);
    }

    #[test]
    fn numeric_read_only_and_case_styles_apply_at_entry() {
        let mut edit = Edit::new(true);
        let mut text = Text::new();
        edit.input(&mut text, NUMBER, Key::Char('k'), false);
        edit.input(&mut text, NUMBER, Key::Char('3'), false);
        edit.input(&mut text, READ_ONLY, Key::Backspace, false);
        edit.input(&mut text, READ_ONLY, Key::Char('x'), false);
        assert_eq!(text.as_str(), "3");
        edit.set(&mut text, UPPER, "next").unwrap();
        assert_eq!(text.as_str(), "NEXT");
        assert!(!edit.modified);
        edit.select(text.as_str(), 0, -1);
        assert!(edit.replace(&mut text, LOWER, "Test"));
        assert_eq!(text.as_str(), "test");
        assert!(edit.set(&mut text, 0, "a\nb").is_err());
        assert_eq!(text.as_str(), "test");
        edit.select(text.as_str(), 0, -1);
        assert!(!edit.replace(&mut text, 0, &"á".repeat(65)));
        assert_eq!(text.as_str(), "test");
    }
}
