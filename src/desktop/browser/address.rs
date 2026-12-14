use super::Address;
use crate::input::Key;
use core::fmt::Write;

const SEARCH: &str = "https://lite.duckduckgo.com/lite/?q=";
const UNSUPPORTED: &str = "Enter a search or a public HTTPS address.";
const TOO_LONG: &str = "This address or search is too long. Shorten it and try again.";

pub(super) fn resolve(input: &str) -> Result<Address, &'static str> {
    let s = input.trim();
    if s.len() > 480 {
        return Err(TOO_LONG);
    }
    if s.is_empty()
        || s.chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err(UNSUPPORTED);
    }

    if let Some(q) = s.strip_prefix('?') {
        return search(q.trim());
    }
    if s.starts_with("lumen://") {
        return Ok(Address::from_str_lossy(s));
    }
    let secure = s
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    let host = if secure { &s[8..] } else { s };
    let authority = host.split(['/', '?', '#']).next().unwrap_or("");
    let spaces = s.chars().any(char::is_whitespace);
    let absolute = secure || (!spaces && authority.contains('.') && !s.starts_with("site:"));
    if absolute {
        if authority.is_empty()
            || authority.contains('@')
            || !host.bytes().all(|b| b.is_ascii_graphic())
            || host.contains(['\\', '<', '>', '"'])
            || !authority.contains('.')
        {
            return Err(UNSUPPORTED);
        }
        let mut dest = Address::from_str_lossy("https://");
        dest.write_str(host).map_err(|_| TOO_LONG)?;
        return Ok(dest);
    }

    if s.contains(['\\', '@'])
        || s.contains("://")
        || s.starts_with(['/', '~', '#'])
        || s.eq_ignore_ascii_case("localhost")
        || (!spaces && s.contains('/'))
        || s.split_whitespace()
            .next()
            .is_some_and(|first| first.contains(':') && !first.starts_with("site:"))
    {
        return Err(UNSUPPORTED);
    }
    search(s)
}

fn search(query: &str) -> Result<Address, &'static str> {
    if query.is_empty() {
        return Err("Type something to search for.");
    }

    let mut url = Address::from_str_lossy(SEARCH);
    for b in query.bytes() {
        match b {
            b' ' => url.write_char('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                url.write_char(b as char)
            }
            _ => write!(url, "%{b:02X}"),
        }
        .map_err(|_| TOO_LONG)?;
    }
    Ok(url)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Entry {
    pub text: Address,
    pub cursor: usize,
    pub focused: bool,
    pub selected: bool,
}

impl Entry {
    pub fn new(text: Address) -> Self {
        Self {
            text,
            cursor: text.len(),
            ..Self::default()
        }
    }

    pub fn focus(&mut self) {
        self.focused = true;
        self.selected = true;
        self.cursor = self.text.len();
    }

    pub fn edit(&mut self, key: Key) -> bool {
        if !self.focused && !matches!(key,Key::Char(c) if !c.is_control() && !c.is_whitespace()) {
            return false;
        }
        let s = self.text.as_str();
        match key {
            Key::Left | Key::Home => {
                self.cursor = if self.selected || key == Key::Home {
                    0
                } else {
                    s[..self.cursor]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(i, _)| i)
                };
            }
            Key::Right | Key::End => {
                self.cursor = if self.selected || key == Key::End {
                    s.len()
                } else {
                    self.cursor + s[self.cursor..].chars().next().map_or(0, char::len_utf8)
                };
            }
            Key::Delete | Key::Backspace if self.selected => {
                self.text.clear();
                self.cursor = 0;
            }
            Key::Delete => {
                self.text.remove(self.cursor);
            }
            Key::Backspace => {
                if let Some((at, _)) = s[..self.cursor].char_indices().next_back() {
                    self.cursor = at;
                    self.text.remove(at);
                }
            }
            Key::Char(c) if !c.is_control() => {
                if self.selected || !self.focused {
                    self.text.clear();
                    self.cursor = 0;
                }
                if self.text.insert(self.cursor, c) {
                    self.cursor += c.len_utf8();
                }
            }
            _ => return false,
        }
        self.focused = true;
        self.selected = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_keywords_and_domains() {
        for (input, expected) in [
            ("elitepvpers", "elitepvpers"),
            ("  rust language  ", "rust+language"),
            ("C++ & café #1", "C%2B%2B+%26+caf%C3%A9+%231"),
            ("?example.org", "example.org"),
            ("x+y?&q=2%", "x%2By%3F%26q%3D2%25"),
            ("site:example.org green tea", "site%3Aexample.org+green+tea"),
            ("1.5 liters", "1.5+liters"),
        ] {
            assert_eq!(
                resolve(input).unwrap().as_str(),
                std::format!("{SEARCH}{expected}")
            );
        }
        assert_eq!(
            resolve("elitepvpers.com").unwrap().as_str(),
            "https://elitepvpers.com"
        );
        assert_eq!(
            resolve("HTTPS://www.iana.org/a?x=1&b=2").unwrap().as_str(),
            "https://www.iana.org/a?x=1&b=2"
        );
        assert_eq!(resolve("lumen://home").unwrap().as_str(), "lumen://home");
    }

    #[test]
    fn no_implicit_search_for_unsafe_targets_or_oversize_queries() {
        for input in [
            "",
            "?",
            "file:///test",
            "http://example.org",
            "javascript:test(1)",
            "mailto:hello@world.com",
            "localhost",
            "local/path",
            "/home/name",
            "user:pwd@site.net",
            "C:\\Users\\Me\\notes",
            "https://example.org/secret key",
            "https://a@b.net",
            "foo\nbar",
        ] {
            assert!(resolve(input).is_err(), "{input}");
        }
        assert_eq!(resolve(&"é".repeat(155)), Err(TOO_LONG));
        assert_eq!(resolve(&"x".repeat(481)), Err(TOO_LONG));
    }

    #[test]
    fn keeps_cursor_on_utf8_boundaries() {
        let mut entry = Entry::new(Address::from_str_lossy("lumen://home"));
        entry.focus();
        for c in "caféine".chars() {
            assert!(entry.edit(Key::Char(c)));
        }
        for key in [
            Key::Left,
            Key::Left,
            Key::Left,
            Key::Backspace,
            Key::Char('è'),
            Key::Delete,
            Key::Home,
            Key::Right,
            Key::Delete,
        ] {
            assert!(entry.edit(key));
            assert!(entry.text.as_str().is_char_boundary(entry.cursor));
        }
        assert_eq!(entry.text.as_str(), "cfène");
        assert_eq!(entry.cursor, 1);
        entry.focus();
        entry.edit(Key::Delete);
        assert!(entry.text.is_empty() && entry.cursor == 0);
    }
}
