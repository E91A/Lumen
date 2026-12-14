use core::fmt::{self, Write};

#[derive(Clone, Copy)]
pub struct Text<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Default for Text<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Text<N> {
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        let mut out = Self::new();
        let _ = out.write_str(s);
        out
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn push(&mut self, c: char) -> bool {
        self.write_char(c).is_ok()
    }

    pub fn pop(&mut self) -> Option<char> {
        let c = self.as_str().chars().next_back()?;
        self.len -= c.len_utf8();
        Some(c)
    }

    pub fn insert(&mut self, at: usize, c: char) -> bool {
        let n = c.len_utf8();
        if self.len + n > N || !self.as_str().is_char_boundary(at) {
            return false;
        }
        self.bytes.copy_within(at..self.len, at + n);
        c.encode_utf8(&mut self.bytes[at..at + n]);
        self.len += n;
        true
    }

    pub fn remove(&mut self, at: usize) -> Option<char> {
        let c = self.as_str().get(at..)?.chars().next()?;
        self.bytes.copy_within(at + c.len_utf8()..self.len, at);
        self.len -= c.len_utf8();
        Some(c)
    }
}

impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut n = (N - self.len).min(s.len());
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        if n == s.len() {
            Ok(())
        } else {
            Err(fmt::Error)
        }
    }
}

impl<const N: usize> PartialEq for Text<N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}
impl<const N: usize> Eq for Text<N> {}

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> fmt::Display for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[macro_export]
macro_rules! text {
    ($n:expr, $($arg:tt)*) => {{
        use core::fmt::Write as _;
        let mut out = $crate::fixed::Text::<$n>::new();
        let _ = write!(out, $($arg)*);
        out
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_preserves_unicode_boundaries() {
        let mut s = Text::<6>::from_str_lossy("大hi");
        assert!(!s.insert(1, 'a'));
        assert!(s.insert(3, 'a'));
        assert!(!s.push('b'));
        assert_eq!(s.remove(0), Some('大'));
        assert_eq!(s.pop(), Some('i'));
        assert_eq!(s.as_str(), "ah");
        assert!(s.write_str("бвг").is_err());
        assert_eq!(s.as_str(), "ahбв");
    }
}
