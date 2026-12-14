use super::{Result, WinError};
use crate::{compat::memory::Space, fixed::Text};

pub(super) const STDIN: u64 = 4;
pub(super) const STDOUT: u64 = 8;
pub(super) const STDERR: u64 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub(super) buffer: u64,
    pub(super) count: u64,
    pub(super) max: usize,
    pub(super) wide: bool,
}

impl ReadRequest {
    pub fn limit(&self) -> usize {
        self.max.saturating_sub(2).min(255)
    }

    pub(super) fn complete(self, mem: &mut Space<'_>, line: &str) -> Result<u64> {
        let mut n = 0;
        let mut out = [0u8; 1024];
        if self.wide {
            for code in line.encode_utf16().chain([13, 10]).take(self.max.min(512)) {
                out[2 * n..2 * n + 2].copy_from_slice(&code.to_le_bytes());
                n += 1;
            }
        } else {
            for byte in line.bytes().chain([13, 10]).take(self.max.min(1024)) {
                out[n] = byte;
                n += 1;
            }
        }
        let bytes = if self.wide { n * 2 } else { n };
        mem.write(self.buffer, &out[..bytes])
            .ok_or(WinError::BadPointer)?;
        super::store_count(mem, self.count, n)?;
        Ok(1)
    }
}

#[derive(Default)]
pub struct Transcript {
    tail: Text<4096>,
    pub discarded: bool,
}

impl Transcript {
    pub fn as_str(&self) -> &str {
        self.tail.as_str()
    }

    pub fn append(&mut self, text: &str) {
        for c in text.chars() {
            self.push(c);
        }
    }

    fn push(&mut self, ch: char) {
        let ch = match ch {
            '\t' => ' ',
            '\n' => '\n',
            c if c.is_control() => return,
            c => c,
        };
        if !self.tail.push(ch) {
            let s = self.tail.as_str();
            let cut = s
                .char_indices()
                .find(|(i, _)| *i >= 1024)
                .map(|p| p.0)
                .unwrap_or(s.len());
            self.tail = Text::from_str_lossy(&s[cut..]);
            self.tail.push(ch);
            self.discarded = true;
        }
    }

    pub(super) fn write(&mut self, bytes: &[u8], wide: bool) {
        if wide {
            let units = bytes
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]));
            for ch in char::decode_utf16(units) {
                self.push(ch.unwrap_or(char::REPLACEMENT_CHARACTER));
            }
        } else if let Ok(text) = core::str::from_utf8(bytes) {
            self.append(text);
        } else {
            for &b in bytes {
                self.push(char::from(b));
            }
        }
    }
}
