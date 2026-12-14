use alloc::{collections::BTreeSet, string::String, vec::Vec};

struct Names<'a>(BTreeSet<&'a str>);

impl Names<'_> {
    fn possible(&self, selector: &str) -> bool {
        if !selector.is_ascii() || selector.contains(['\\', '|']) {
            return true;
        }
        let token = selector.as_bytes();
        let mut i = 0;
        while i < token.len() {
            let first = token[i];
            if first == b':' || first == b'[' {
                break;
            }
            if first == b'*' || first.is_ascii_whitespace() || matches!(first, b'>' | b'+' | b'~') {
                i += 1;
                continue;
            }
            let start = i;
            let name = matches!(first, b'#' | b'.');
            if name {
                i += 1;
            }
            let ident = i;
            while i < token.len()
                && (token[i].is_ascii_alphanumeric() || matches!(token[i], b'_' | b'-'))
            {
                i += 1;
            }
            if i == ident {
                return true;
            }
            let key = &selector[start..i];
            if !self.0.contains(key)
                && (name
                    || !key.bytes().any(|b| b.is_ascii_uppercase())
                    || !self.0.contains(key.to_ascii_lowercase().as_str()))
            {
                return false;
            }
        }
        true
    }

    fn keep(&self, list: &str) -> bool {
        if list.contains(['\'', '"', '\\', '(', '[']) && list.contains(',') {
            return true;
        }
        list.split(',').any(|s| self.possible(s.trim()))
    }
}

const MAX_RESULT: usize = 160 * 1024;
const MAX_GROUPS: usize = 4;
const MAX_HEAD: usize = 16 * 1024;

pub struct Rules<'a> {
    names: Names<'a>,
    head: Vec<u8>,
    result: Vec<u8>,
    groups: [(usize, usize); MAX_GROUPS],
    depth: usize,
    nesting: usize,
    copying: bool,
    quote: u8,
    escaped: bool,
    slash: bool,
    comment: bool,
    star: bool,
}

impl<'a> Rules<'a> {
    pub fn new(keys: &'a str) -> Option<Self> {
        if keys.len() > 48 * 1024 || keys.lines().count() > 4096 {
            return None;
        }
        Some(Self {
            names: Names(keys.lines().collect()),
            head: Vec::new(),
            result: Vec::new(),
            groups: [(0, 0); MAX_GROUPS],
            depth: 0,
            nesting: 0,
            copying: false,
            quote: 0,
            escaped: false,
            slash: false,
            comment: false,
            star: false,
        })
    }

    fn emit(&mut self, byte: u8) -> Option<()> {
        if self.result.len() >= MAX_RESULT {
            return None;
        }
        if self.result.len() == self.result.capacity() {
            self.result.try_reserve(1).ok()?;
        }
        self.result.push(byte);
        Some(())
    }

    fn append(&mut self, byte: u8) -> Option<()> {
        if self.nesting == 0 {
            if self.head.is_empty() && byte.is_ascii_whitespace() {
                self.head.push(byte);
                return Some(());
            }
            if self.head.len() == 1
                && self.head[0].is_ascii_whitespace()
                && byte.is_ascii_whitespace()
            {
                return Some(());
            }
            if self.head.len() >= MAX_HEAD {
                return None;
            }
            if self.head.len() == self.head.capacity() {
                self.head.try_reserve(1).ok()?;
            }
            self.head.push(byte);
        } else if self.copying {
            self.emit(byte)?;
        }
        Some(())
    }

    fn open(&mut self) -> Option<()> {
        let text = core::str::from_utf8(&self.head)
            .ok()?
            .trim_start_matches('\u{feff}');
        let selector = text.trim();
        let group = ["@media", "@layer", "@supports"].iter().any(|rule| {
            selector
                .get(..rule.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(rule))
        });
        let include = group
            || (!selector.starts_with('@') && !selector.is_empty() && self.names.keep(selector));
        let before = self.result.len();
        if include {
            if text.len() + 1 > MAX_RESULT - before {
                return None;
            }
            self.result.try_reserve(text.len() + 1).ok()?;
            self.result.extend_from_slice(text.as_bytes());
            self.result.push(b'{');
        }
        self.head.clear();
        if group {
            *self.groups.get_mut(self.depth)? = (before, self.result.len());
            self.depth += 1;
        } else {
            self.nesting = 1;
            self.copying = include;
        }
        Some(())
    }

    fn token(&mut self, byte: u8) -> Option<()> {
        if self.nesting != 0 {
            self.append(byte)?;
            if byte == b'{' {
                self.nesting += 1;
            }
            if byte == b'}' {
                self.nesting -= 1;
            }
        } else {
            match byte {
                b'{' => self.open()?,
                b'}' => {
                    self.depth = self.depth.checked_sub(1)?;
                    self.head.clear();
                    let (before, body) = self.groups[self.depth];
                    if body == self.result.len() {
                        self.result.truncate(before);
                    } else {
                        self.emit(b'}')?;
                    }
                }

                b';' => self.head.clear(),
                _ => self.append(byte)?,
            }
        }
        Some(())
    }

    pub fn push(&mut self, bytes: &[u8]) -> Option<()> {
        for &byte in bytes {
            if byte == 0 {
                return None;
            }
            if self.comment {
                if self.star && byte == b'/' {
                    self.comment = false;
                }
                self.star = byte == b'*';
                continue;
            }
            if self.slash {
                self.slash = false;
                if byte == b'*' {
                    self.comment = true;
                    self.star = false;
                    continue;
                }
                self.append(b'/')?;
            }
            if self.escaped {
                self.escaped = false;
                self.append(byte)?;
            } else if byte == b'\\' {
                self.escaped = true;
                self.append(byte)?;
            } else if self.quote != 0 {
                if byte == self.quote {
                    self.quote = 0;
                }
                self.append(byte)?;
            } else if matches!(byte, b'\'' | b'"') {
                self.quote = byte;
                self.append(byte)?;
            } else if byte == b'/' {
                self.slash = true;
            } else {
                self.token(byte)?;
            }
        }
        Some(())
    }

    pub fn finish(self) -> Option<String> {
        if self.depth != 0 || self.nesting != 0 || self.escaped || self.quote != 0 || self.comment {
            return None;
        }
        String::from_utf8(self.result).ok()
    }
}

pub fn filter(source: &str, keys: &str) -> Option<String> {
    if source.len() > MAX_RESULT {
        return None;
    }
    let mut rules = Rules::new(keys)?;
    rules.push(source.as_bytes())?;
    rules.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_source_order_selector_groups_and_conditional_effects() {
        let source = r#".unused {a:b}div > .item:hover{ color:red }#missing{z:1}
@media (max-width: 700px){p{z:2}BODY.item{content:"}"}}
@media all {.absent{z:3}}#x, .absent { color:green }div:not(.absent){a:b}"#;
        let result = filter(source, "div\nbody\n.item\n#x").unwrap();
        assert_eq!(
            result,
            r#"div > .item:hover{ color:red }
@media (max-width: 700px){BODY.item{content:"}"}}#x, .absent { color:green }div:not(.absent){a:b}"#
        );
    }

    #[test]
    fn keeps_uncertain_selectors_and_limits_nesting() {
        for selector in [
            r".test\:a",
            ":is(section,article)",
            "div[title='.unseen']",
            "é",
            "*",
        ] {
            let css = alloc::format!("{selector}{{a:b}}");
            assert_eq!(filter(&css, "div").unwrap(), css);
        }
        assert!(filter("@media all { .x{a:b}", "div").is_none());
        assert!(filter(&"@media all {".repeat(7), "div").is_none());
    }

    #[test]
    fn chunks_can_split_any_token_and_match_budget_is_checked() {
        let input="/* ignored { */main{content:'/*🌸*/}'}@supports (display:grid){main{background:url(/p)}}";
        let expected = filter(input, "main").unwrap();
        assert_eq!(
            expected,
            "main{content:'/*🌸*/}'}@supports (display:grid){main{background:url(/p)}}"
        );
        for length in 1..input.len() {
            let mut rules = Rules::new("main").unwrap();
            for bytes in input.as_bytes().chunks(length) {
                rules.push(bytes).unwrap();
            }
            assert_eq!(rules.finish().unwrap(), expected);
        }
        let mut rules = Rules::new("p").unwrap();
        assert!(rules.push("p{x:y}".repeat(30_000).as_bytes()).is_none());
    }

    #[test]
    fn thousands_of_dead_rules_cannot_displace_a_late_match() {
        let mut css = String::new();
        for n in 0..2500 {
            css.push_str(&alloc::format!(".unknown{n}{{padding:14px;color:#ff2211}}"));
        }
        css.push_str("main h2.title{color:blue}");
        assert_eq!(
            filter(&css, "main\nh2\n.title").unwrap(),
            "main h2.title{color:blue}"
        );
    }
}
