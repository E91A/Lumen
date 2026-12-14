use crate::profile::vault::{MAX_PASSWORD, MIN_PASSWORD};
use zeroize::Zeroize;

pub(super) struct Secret {
    bytes: [u8; MAX_PASSWORD],
    len: usize,
}
impl Default for Secret {
    fn default() -> Self {
        Self {
            bytes: [0; MAX_PASSWORD],
            len: 0,
        }
    }
}
impl Secret {
    pub fn clear(&mut self) {
        self.bytes.zeroize();
        self.len = 0;
    }

    pub fn push(&mut self, ch: char) -> bool {
        if !matches!(ch, ' '..='~') || self.len == MAX_PASSWORD {
            return false;
        }
        self.bytes[self.len] = ch as u8;
        self.len += 1;
        true
    }

    pub fn pop(&mut self) {
        if self.len > 0 {
            self.len -= 1;
            self.bytes[self.len].zeroize();
        }
    }

    pub fn expose(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    pub fn valid(&self) -> bool {
        self.len >= MIN_PASSWORD && self.expose().iter().any(|b| *b != b' ')
    }

    pub fn matches(&self, other: &Self) -> bool {
        self.expose() == other.expose()
    }

    pub fn len(&self) -> usize {
        self.len
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
    }
}
