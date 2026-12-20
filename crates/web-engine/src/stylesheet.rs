mod names;

use alloc::{string::String, vec::Vec};
use names::Names;

const MAX_RESULT: usize = 160 * 1024;
const MAX_GROUPS: usize = 8;
const MAX_HEAD: usize = 16 * 1024;

pub struct Rules<'a> {
    names: Names<'a>,
    head: Vec<u8>,
    start: usize,
    parens: usize,
    skipping: bool,
    limited: bool,
    result: Vec<u8>,
    limit: usize,
    groups: [(usize, usize); MAX_GROUPS],
    depth: usize,
    nesting: usize,
    copying: bool,
    preamble: bool,
    quote: u8,
    escaped: bool,
    slash: bool,
    comment: bool,
    star: bool,
}

impl<'a> Rules<'a> {
    pub fn new(keys: &'a str) -> Option<Self> {
        Self::with_limit(keys, MAX_RESULT)
    }

    pub fn with_limit(keys: &'a str, limit: usize) -> Option<Self> {
        if !(MAX_RESULT..=2 * MAX_RESULT).contains(&limit)
            || keys.len() > 48 * 1024
            || keys.lines().count() > 4096
        {
            return None;
        }
        Some(Self {
            names: Names(keys.lines().collect()),
            head: Vec::new(),
            start: 0,
            parens: 0,
            skipping: false,
            limited: false,
            result: Vec::new(),
            limit,
            groups: [(0, 0); MAX_GROUPS],
            depth: 0,
            nesting: 0,
            copying: false,
            preamble: true,
            quote: 0,
            escaped: false,
            slash: false,
            comment: false,
            star: false,
        })
    }

    fn emit(&mut self, byte: u8) -> Option<()> {
        if self.result.len() >= self.limit - self.depth {
            return None;
        }
        if self.result.len() == self.result.capacity() {
            self.result.try_reserve(1).ok()?
        }
        self.result.push(byte);
        Some(())
    }

    fn discard(&mut self) {
        self.result.truncate(self.start);
        self.copying = false;
        self.skipping = true;
        self.limited = true;
    }

    fn append(&mut self, byte: u8) -> Option<()> {
        if self.skipping {
            return Some(());
        }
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
            if self.head.len() == MAX_HEAD {
                self.discard();
                return Some(());
            }
            if self.head.len() == self.head.capacity() {
                self.head.try_reserve(1).ok()?
            }
            self.head.push(byte);
        } else if self.copying {
            if self.result.len() >= self.limit - self.depth {
                self.discard()
            } else {
                self.emit(byte)?
            }
        }
        Some(())
    }

    fn selector(&mut self, last: bool) -> Option<bool> {
        if self.skipping {
            return Some(false);
        }
        let text = core::str::from_utf8(&self.head)
            .ok()?
            .trim_start_matches('\u{feff}');
        let selector = text.trim();
        let property = selector.starts_with('@')
            && selector
                .split_once(char::is_whitespace)
                .is_some_and(|(key, value)| {
                    key.eq_ignore_ascii_case("@property") && value.trim_start().starts_with("--")
                });
        let group = selector.starts_with('@') && !property;
        if property {
            if !last || self.start != self.result.len() {
                return Some(false);
            }
        } else if group {
            if !last
                || self.start != self.result.len()
                || !["@media", "@layer", "@supports", "@container"]
                    .iter()
                    .any(|rule| {
                        selector
                            .get(..rule.len())
                            .is_some_and(|s| s.eq_ignore_ascii_case(rule))
                    })
            {
                return Some(false);
            }
        } else if selector.is_empty() || !self.names.possible(selector) {
            return Some(false);
        }
        let comma = self.result.len() != self.start;
        let need = text.len() + usize::from(comma);
        if need + 2 > self.limit - self.result.len() - self.depth {
            self.discard();
            return Some(false);
        }
        self.result.try_reserve(need).ok()?;
        if comma {
            self.result.push(b',')
        }
        self.result.extend_from_slice(text.as_bytes());
        Some(group)
    }

    fn open(&mut self) -> Option<()> {
        self.preamble = false;
        let group = self.selector(true)?;
        self.head.clear();
        let include = self.result.len() > self.start;
        if include {
            self.emit(b'{')?
        }
        if group {
            *self.groups.get_mut(self.depth)? = (self.start, self.result.len());
            self.depth += 1;
            self.start = self.result.len();
        } else {
            self.nesting = 1;
            self.copying = include;
        }
        Some(())
    }

    fn reset(&mut self) {
        self.start = self.result.len();
        self.skipping = false;
        self.head.clear();
    }

    fn statement(&mut self) -> Option<()> {
        self.result.truncate(self.start);
        if self.preamble && !self.skipping && self.depth == 0 {
            let rule = core::str::from_utf8(&self.head)
                .ok()?
                .trim_start_matches('\u{feff}')
                .trim();
            let keyword = rule
                .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '@' | '-' | '_'))
                .next()?;
            if keyword.eq_ignore_ascii_case("@import") {
                if rule.len() < self.limit - self.result.len() {
                    self.result.try_reserve(rule.len() + 1).ok()?;
                    self.result.extend_from_slice(rule.as_bytes());
                    self.result.push(b';');
                } else {
                    self.limited = true;
                    self.preamble = false;
                }
            } else if !keyword.eq_ignore_ascii_case("@charset")
                && !keyword.eq_ignore_ascii_case("@layer")
            {
                self.preamble = false;
            }
        } else {
            self.preamble = false;
        }
        self.reset();
        Some(())
    }

    fn token(&mut self, byte: u8) -> Option<()> {
        if self.nesting != 0 {
            self.append(byte)?;
            if byte == b'{' {
                self.nesting += 1
            }
            if byte == b'}' {
                self.nesting -= 1;
                if self.nesting == 0 {
                    self.reset()
                }
            }
            return Some(());
        }
        match byte {
            b'[' | b'(' => self.parens += 1,
            b']' | b')' => self.parens = self.parens.checked_sub(1)?,
            _ => {}
        }
        if self.parens != 0 {
            return self.append(byte);
        }
        match byte {
            b',' if !self.is_at_rule() => {
                self.preamble = false;
                self.selector(false)?;
                self.head.clear()
            }
            b'{' => self.open()?,
            b'}' => {
                self.depth = self.depth.checked_sub(1)?;
                self.result.truncate(self.start);
                let (before, body) = self.groups[self.depth];
                if body == self.result.len() {
                    self.result.truncate(before)
                } else {
                    self.emit(b'}')?
                }
                self.reset()
            }
            b';' => self.statement()?,
            _ => self.append(byte)?,
        }
        Some(())
    }

    fn is_at_rule(&self) -> bool {
        let head = self.head.trim_ascii_start();
        head.strip_prefix(b"\xef\xbb\xbf")
            .unwrap_or(head)
            .trim_ascii_start()
            .starts_with(b"@")
    }

    pub fn limited(&self) -> bool {
        self.limited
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
                    if self.preamble && !self.head.is_empty() {
                        self.append(b' ')?;
                    }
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

    pub fn finish(mut self) -> Option<String> {
        if self.parens != 0
            || self.depth != 0
            || self.nesting != 0
            || self.escaped
            || self.quote != 0
            || self.comment
        {
            return None;
        }
        self.result.truncate(self.start);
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
    fn registrations_are_declarations_and_follow_their_conditional_group() {
        let css = "@layer ui{@property --hue{syntax:'*';inherits:false;initial-value:teal}.unused{x:y}}p{color:var(--hue)}";
        let result = filter(css, "p").unwrap();
        assert_eq!(result, css.replace(".unused{x:y}", ""));
    }

    #[test]
    fn imports_stay_at_the_start_of_filtered_style_sheets() {
        let css = r#"@charset "UTF-8"; @layer theme, utility;
            @IMPORT/*link*/url("base.css") screen;
            @import 'spare.css';
            .missing { color:red }
            @import "late.css";
            @media screen{ @import 'nested.css'; p{color:navy} }"#;
        let result = filter(css, "p").unwrap();
        assert!(
            result.starts_with(r#"@IMPORT url("base.css") screen;@import 'spare.css';"#),
            "{result}"
        );
        assert!(!result.contains("late.css"));
        assert!(!result.contains("nested.css"));
        assert!(result.contains("p{color:navy}"));
        let bad = filter(
            r#"@im/**/port "bad.css"; @import "also-bad.css"; p{color:red}"#,
            "p",
        )
        .unwrap();
        assert!(!bad.contains(".css"));
    }

    #[test]
    fn keeps_source_order_selector_groups_and_conditional_effects() {
        let source = r#".unused {a:b}div > .item:hover{ color:red }#missing{z:1}
@media (max-width: 700px){p{z:2}BODY.item{content:"}"}}
@media all {.absent{z:3}}#x, .absent { color:green }div:not(.absent){a:b}"#;
        let result = filter(source, "div\nbody\n.item\n#x").unwrap();
        assert_eq!(
            result,
            r#"div > .item:hover{ color:red }
@media (max-width: 700px){BODY.item{content:"}"}}#x{ color:green }div:not(.absent){a:b}"#
        );
    }

    #[test]
    fn keeps_uncertain_selectors_and_limits_nesting() {
        for selector in [
            r".test|a",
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
        rules.push("p{x:y}".repeat(30_000).as_bytes()).unwrap();
        assert!(rules.limited());
        let text = rules.finish().unwrap();
        assert!(text.len() <= MAX_RESULT);
        assert!(text.ends_with("p{x:y}"));
    }

    #[test]
    fn passive_attribute_inventory_preserves_nested_and_uncertain_selectors() {
        let css="a[missing]{a:b}a[DATA-STATE='hidden']{c:d}a:not([missing]){e:f}[open]{g:h}[other^='x']{i:j}a[lang|='fr']{k:l}";
        assert_eq!(filter(css, "a").unwrap(), css);
        let text = filter(css, "a\n@\n@open\n@data-state").unwrap();
        assert_eq!(
            text,
            "a[DATA-STATE='hidden']{c:d}a:not([missing]){e:f}[open]{g:h}a[lang|='fr']{k:l}"
        );
    }

    #[test]
    fn filter_ignores_nested_alternatives_and_prunes_irrelevant_siblings() {
        let css = r#".no[data-a='a,b'],#missing:where(.a,.b){p:q}.here:is(.x,:not([name="]"])),p .gone{c:d}[title='.z'] .absent{g:h}.here:hover + .there{v:w}"#;
        let output = filter(css, "div\np\n.here\n.there").unwrap();
        assert_eq!(
            output,
            r#".here:is(.x,:not([name="]"])){c:d}.here:hover + .there{v:w}"#
        );
    }

    #[test]
    fn matches_escape_sequences_before_applying_the_page_budget() {
        let css = r".w-1\/2,.btn\:dark,.m\+4,.not\,listed,.\31 0px,.\26 x{a:b}";
        let output = filter(css, ".w-1/2\n.btn:dark\n.10px\n.&x").unwrap();
        assert_eq!(output, r".w-1\/2,.btn\:dark,.\31 0px,.\26 x{a:b}");
        let mut rules = Rules::new(".w-1/2").unwrap();
        for n in 0..4000 {
            rules
                .push(
                    alloc::format!(
                        r".other\:{n}:is(.large,.small),[data-kind='x,y'] .missing{{padding:14px}}"
                    )
                    .as_bytes(),
                )
                .unwrap();
        }
        rules.push(css.as_bytes()).unwrap();
        assert_eq!(rules.finish().unwrap(), r".w-1\/2{a:b}");
    }

    #[test]
    fn streams_large_selector_lists_across_small_chunks() {
        let mut rules = Rules::new("main\n.live").unwrap();
        let mut source = String::from("@media screen, print{@layer ui{main,");
        for i in 0..4000 {
            source.push_str(&alloc::format!(
                r#".z{i}:is(.large,.compact)[data-label='x,y'],"#
            ));
        }
        source.push_str(".live{color:red}}}");
        for bytes in source.as_bytes().chunks(17) {
            rules.push(bytes).unwrap()
        }
        assert!(!rules.limited());
        assert_eq!(
            rules.finish().unwrap(),
            "@media screen, print{@layer ui{main,.live{color:red}}}"
        );
    }

    #[test]
    fn recovers_into_the_next_complete_rule_without_exposing_partial_declarations() {
        let mut rules = Rules::new("p\nh1").unwrap();
        rules.push(b"@media all{p{x:1}p{content:'").unwrap();
        rules.push(&alloc::vec![b'a';MAX_RESULT]).unwrap();
        rules.push(b"'}h1{color:blue}}p,").unwrap();
        rules.push(&alloc::vec![b'x';MAX_HEAD+6]).unwrap();
        rules.push(b"{color:pink}p{z:1}h1,").unwrap();
        assert!(rules.limited());
        assert_eq!(
            rules.finish().unwrap(),
            "@media all{p{x:1}h1{color:blue}}p{z:1}"
        );
        let deep = "@media all{".repeat(7) + "p{font-size:12px}" + &"}".repeat(7);
        assert_eq!(filter(&deep, "p").unwrap(), deep);
        assert!(filter(&("@layer ui{".repeat(9) + "p{p:q}" + &"}".repeat(9)), "p").is_none());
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
