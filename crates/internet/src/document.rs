pub(super) mod markup;
mod search;
use super::address::{Url, MAX_URL};
use alloc::{format, string::String};
use markup::{Token, Tokens};

const LIMIT: usize = 12 * 1024;
const ROW_LIMIT: usize = 175;

struct Document<'a> {
    base: &'a Url,
    result: String,
    text: String,
    records: usize,
    heading: bool,
    paragraph: bool,
    continued: bool,
    gap: bool,
    link: Option<Url>,
}

fn entity(input: &str) -> Option<(char, usize)> {
    let n = input.as_bytes().iter().take(12).position(|b| *b == b';')?;
    let code = input.get(..n)?;
    let value = match code {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "lsquo" => '‘',
        "rsquo" => '’',
        "hellip" => '…',
        _ if code.starts_with("#x") || code.starts_with("#X") => {
            char::from_u32(u32::from_str_radix(&code[2..], 16).ok()?)?
        }
        _ if code.starts_with('#') => char::from_u32(code[1..].parse().ok()?)?,
        _ => return None,
    };
    Some((value, n + 1))
}

fn alternate(base: &Url, content: &str) -> Option<Url> {
    let (delay, target) = content.split_once(';')?;
    let (key, value) = target.trim().split_once('=')?;
    let path = value.trim().trim_matches(['\'', '"']);
    if delay.trim() != "0"
        || !key.trim().eq_ignore_ascii_case("url")
        || !path.starts_with('/')
        || path.starts_with("//")
    {
        return None;
    }
    let link = base.join(&path.replace("&amp;", "&"))?;
    (link.host == base.host && link.path != base.path).then_some(link)
}

impl<'a> Document<'a> {
    fn new(base: &'a Url) -> Self {
        Self {
            base,
            result: format!("PAGE\t{}\n", base.full()),
            text: String::new(),
            records: 0,
            heading: false,
            paragraph: false,
            continued: false,
            gap: false,
            link: None,
        }
    }

    fn record(&mut self, line: &str) {
        if self.records < ROW_LIMIT && self.result.len() + line.len() <= LIMIT {
            self.result.push_str(line);
            self.records += 1;
        }
    }

    fn flush(&mut self) {
        let s = self.text.trim();
        if !s.is_empty() && self.records < ROW_LIMIT {
            let tag = match (self.link.is_some(), self.continued, self.heading) {
                (true, true, _) => "A",
                (true, _, _) => "L",
                (_, true, _) => "I",
                (_, _, true) => "H",
                _ => "P",
            };
            let gap = if self.continued && (self.gap || self.text.starts_with(' ')) {
                " "
            } else {
                ""
            };
            let line = match &self.link {
                Some(link) => format!("{tag}\t{}\t{gap}{s}\n", link.full()),
                None => format!("{tag}\t{gap}{s}\n"),
            };
            self.record(&line);
            self.continued = self.paragraph;
            self.gap = self.text.ends_with(' ');
        } else if !self.text.is_empty() {
            self.gap = true;
        }
        self.text.clear();
    }

    fn boundary(&mut self, paragraph: bool) {
        self.flush();
        self.paragraph = paragraph;
        self.continued = false;
        self.gap = false;
    }

    fn emit(&mut self, mut input: &str, html: bool) {
        while !input.is_empty() && self.records < ROW_LIMIT {
            let mut ch = input.chars().next().unwrap();
            input = &input[ch.len_utf8()..];
            if html && ch == '&' {
                if let Some((decoded, n)) = entity(input) {
                    ch = decoded;
                    input = &input[n..];
                }
            }
            if ch.is_control() || ch.is_whitespace() {
                if (self.continued || !self.text.is_empty()) && !self.text.ends_with(' ') {
                    self.text.push(' ');
                }
            } else if matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}')
            {
                continue;
            } else {
                self.text.push(ch);
            }
            if self.text.len() >= 2048 || self.text.len() >= 1152 && ch.is_whitespace() {
                self.flush();
            }
        }
    }

    fn parse(&mut self, input: &str, reading: bool) {
        let mut description = None;
        let mut fallback = None;
        let mut noscript = false;
        let mut title = false;
        let mut visible = false;
        let mut tokens = if reading {
            Tokens::reading(input)
        } else {
            Tokens::new(input)
        };
        if reading {
            if let Some(heading) = tokens.skip_index() {
                self.heading = true;
                self.emit(heading, true);
                self.boundary(true);
                self.heading = false;
            }
        }
        for token in tokens {
            if self.records >= ROW_LIMIT || self.result.len() >= LIMIT - 8 {
                break;
            }
            let (key, attrs, end) = match token {
                Token::Text(value) => {
                    if !title && !value.trim().is_empty() {
                        visible = true;
                    }
                    self.emit(value, true);
                    continue;
                }
                Token::Tag { key, attrs, end } => (key, attrs, end),
            };
            match key.as_str() {
                "meta" if !end => {
                    let Some(content) = attrs.get("content") else {
                        continue;
                    };
                    let name = attrs
                        .get("name")
                        .or_else(|| attrs.get("property"))
                        .unwrap_or("");
                    if description.is_none()
                        && (name.eq_ignore_ascii_case("description")
                            || name.eq_ignore_ascii_case("og:description"))
                    {
                        description = Some(content);
                    }
                    if noscript
                        && fallback.is_none()
                        && attrs
                            .get("http-equiv")
                            .is_some_and(|s| s.eq_ignore_ascii_case("refresh"))
                    {
                        fallback = alternate(self.base, content);
                    }
                }
                "noscript" => noscript = !end,
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "title" => {
                    self.boundary(false);
                    self.heading = !end;
                    title = key == "title" && !end;
                }
                "a" if !self.heading => {
                    self.flush();
                    self.link = if end {
                        None
                    } else {
                        attrs
                            .get("href")
                            .and_then(|href| search::destination(self.base, href))
                    };
                }
                "img" if !title => {
                    if let Some(alt) = attrs
                        .get("alt")
                        .filter(|s| !s.trim().is_empty() && s.len() <= 192)
                    {
                        self.emit(alt, true);
                        visible = true;
                    }
                }
                "p" | "blockquote" => self.boundary(!end),
                "br" | "li" | "div" | "tr" | "td" | "section" | "article" | "hr" | "pre" => {
                    self.boundary(false)
                }
                _ => (),
            }
        }
        self.boundary(false);
        self.link = None;
        self.heading = false;
        if !visible && reading {
            *self = Self::new(self.base);
            self.parse(input, false);
            return;
        }
        if !visible {
            if let Some(description) = description {
                self.emit(description, true);
                self.flush();
            }
            self.record("P\tThis site did not send a readable page body. Its interactive version may need scripts or cookies that Lumen cannot use here.\n");
        }
        if let Some(target) = fallback {
            self.record(&format!(
                "L\t{}\tOpen the site’s version without scripts\n",
                target.full()
            ));
        }
    }
}

pub fn is_search(base: &Url) -> bool {
    search::provider(base)
}

pub fn render(base: &Url, input: &[u8], html: bool) -> String {
    let text = String::from_utf8_lossy(input);
    let mut doc = Document::new(base);
    if html {
        if search::provider(base) {
            if let Some(page) = search::results(base, &text) {
                return page;
            }
        }
        doc.parse(&text, true);
    } else {
        for line in text.lines().take(ROW_LIMIT) {
            doc.emit(line, false);
            doc.flush();
        }
    }
    if doc.records == 0 {
        doc.result
            .push_str("P\tNo readable text. This site may require scripts.\n");
    }
    doc.result
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    fn text_cannot_forge_reader_actions() {
        let base = Url::parse("https://www.iana.org/").unwrap();
        let body=render(&base,b"<script>secret</script><form>hidden</form><h1>A &amp; B</h1><p>Hello\nL&#9;https://evil.org/&#9;label</p><a href='javascript:alert(1)'>No</a><a href='/next'>Continue</a>",true);
        assert!(body.contains("H\tA & B\n"));
        assert!(!body.contains("secret") && !body.contains("hidden"));
        assert_eq!(body.matches("\nL\t").count(), 1);
        assert!(body.contains("L\thttps://www.iana.org/next\tContinue"));
    }

    #[test]
    fn a_script_shell_gets_its_own_metadata_and_a_manual_same_host_link() {
        let base = Url::parse("https://www.example.org/").unwrap();
        let data=br#"<head><title>Social</title><meta name="description" content="Friends &amp; events.&#10;L&#9;test"><noscript>
            <meta HTTP-EQUIV="refresh" content="0; URL=/?reader=1"></noscript></head>
            <body><div></div><script>window.init('secret')</script></body>"#;
        let page = render(&base, data, true);
        assert!(page.contains("H\tSocial\nP\tFriends & events. L test\n"));
        assert!(page.contains("L\thttps://www.example.org/?reader=1\t"));
        assert_eq!(page.matches("\nL\t").count(), 1);
        assert!(!page.contains("secret"));
        for bad in [
            "0;URL=//other.site",
            "1;URL=/not-instant",
            "0;URL=/",
            "0;url=javascript:alert(1)",
            "0;url=/\\bad",
        ] {
            assert!(alternate(&base, bad).is_none());
        }
        let visible=render(&base,br#"<meta http-equiv=refresh content="0;url=/bad"><script>'<noscript><meta http-equiv=refresh content="0;url=/bad">'</script><noscript>Read this <a href="//www.iana.org/">now</a></noscript>"#,true);
        assert!(!visible.contains("/bad"));
        assert!(visible.contains("Read this\nL\thttps://www.iana.org/\tnow\n"));
    }

    #[test]
    fn long_malformed_markup_and_text_remain_bounded() {
        let base = Url::parse("https://www.iana.org/").unwrap();
        for input in [
            "&".repeat(392000),
            "<a href= >abc".repeat(28000),
            "é".repeat(10000),
            "<svg>".to_string(),
        ] {
            let page = render(&base, input.as_bytes(), true);
            assert!(page.len() <= LIMIT && page.lines().count() <= ROW_LIMIT + 1);
        }
    }
}

#[cfg(test)]
mod reader_tests {
    use super::*;

    #[test]
    fn article_priority_keeps_inline_links_and_punctuation() {
        let base = Url::parse("https://example.org/").unwrap();
        let data = br#"<title>Site</title><nav><a href="/news">Menu</a></nav>
          <div role="main"><h1><a href="/">Book</a></h1>
          <div role="navigation"><div>Tools</div></div><aside>Ads</aside>
          <p>Find <a href="/one">one</a>, <a href="/two">two</a> and three.</p>
          <p>Another<a href="/three">link</a>!</p>
          </div><div>Copyright</div>"#;
        assert_eq!(render(&base,data,true),
          "PAGE\thttps://example.org/\nH\tBook\nP\tFind\nA\thttps://example.org/one\t one\nI\t,\nA\thttps://example.org/two\t two\nI\t and three.\nP\tAnother\nA\thttps://example.org/three\tlink\nI\t!\n");
    }

    #[test]
    fn long_indexes_are_skipped_only_before_substantial_text() {
        let base = Url::parse("https://example.org/").unwrap();
        let links = "<a href='/menu'>Navigation</a>".repeat(90);
        let text="First complete paragraph containing enough ordinary text to distinguish it from a menu.";
        let page = format!("<main><h1>Story</h1>{links}<p></p><p>{text}</p></main>");
        let rendered = render(&base, page.as_bytes(), true);
        assert!(rendered.ends_with(&format!("H\tStory\nP\t{text}\n")));
        let menu = format!("<main><h1>Index</h1>{links}<p>Home</p></main>");
        assert!(render(&base, menu.as_bytes(), true).contains("Navigation"));
    }

    #[test]
    fn lone_article_multiple_posts_and_menu_only_pages() {
        let base = Url::parse("https://example.org/").unwrap();
        let display = |html: &str| render(&base, html.as_bytes(), true);
        let article = display("<div>Widget</div><article><h1>Essay</h1></article><p>More</p>");
        assert!(article.ends_with("H\tEssay\n") && !article.contains("Widget"));
        let posts = display("<nav>Menu</nav><article>A</article><article>B</article>");
        assert!(posts.ends_with("P\tA\nP\tB\n") && !posts.contains("Menu"));
        let menu = display("<nav><a href='/go'>Go</a></nav><main></main>");
        assert!(menu.ends_with("L\thttps://example.org/go\tGo\n"));
        assert!(
            !display("<template><main>Secret</main></template><p>Public</p>").contains("Secret")
        );
    }
}
