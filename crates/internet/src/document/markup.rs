use alloc::string::String;

pub enum Token<'a> {
    Text(&'a str),
    Tag {
        key: String,
        attrs: Attrs<'a>,
        end: bool,
    },
}

#[derive(Clone, Copy)]
pub struct Attrs<'a>(pub(super) &'a str);

impl<'a> Attrs<'a> {
    pub fn get(self, name: &str) -> Option<&'a str> {
        let mut rest = self.0;
        let mut found = None;
        while !rest.is_empty() {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            let Some(k) = rest.find(|c: char| c.is_ascii_whitespace() || c == '=') else {
                break;
            };
            let key = &rest[..k];
            if key.is_empty() {
                return None;
            }
            rest = rest[k..].trim_start();
            let Some(value) = rest.strip_prefix('=') else {
                continue;
            };
            rest = value.trim_start();
            let (value, tail) = match rest.as_bytes().first()? {
                b'"' | b'\'' => rest[1..].split_once(rest.as_bytes()[0] as char)?,
                _ => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
            };
            if key.eq_ignore_ascii_case(name) && found.replace(value).is_some() {
                return None;
            }
            rest = tail;
        }
        found
    }

    pub fn class(self, name: &str) -> bool {
        self.get("class")
            .is_some_and(|s| s.split_ascii_whitespace().any(|token| token == name))
    }
}

pub(super) fn tag_end(tail: &str) -> Option<usize> {
    let mut quote = 0;
    for (i, b) in tail.bytes().enumerate() {
        match b {
            b'>' if quote == 0 => return Some(i),
            b'"' | b'\'' if quote == 0 => quote = b,
            _ if b == quote => quote = 0,
            _ => (),
        }
    }
    None
}

fn after_raw_text<'a>(mut text: &'a str, tag: &str) -> &'a str {
    while let Some((_, tail)) = text.split_once("</") {
        if tail
            .get(..tag.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(tag))
            && tail
                .as_bytes()
                .get(tag.len())
                .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
        {
            return tag_end(tail).map_or("", |end| &tail[end + 1..]);
        }
        text = tail;
    }
    ""
}

#[derive(Clone)]
pub struct Tokens<'a> {
    rest: &'a str,
    hidden: Option<(String, usize)>,
    reading: bool,
    assets: bool,
    scope: Option<(String, usize)>,
}

impl<'a> Tokens<'a> {
    pub fn new(rest: &'a str) -> Self {
        Self {
            rest,
            hidden: None,
            reading: false,
            assets: false,
            scope: None,
        }
    }

    pub fn assets(input: &'a str) -> Self {
        Self {
            assets: true,
            ..Self::new(input)
        }
    }

    pub fn skip_index(&mut self) -> Option<&'a str> {
        let mut scan = self.clone();
        let mut in_title = false;
        let mut title = None;
        let mut link = false;
        let mut links = 0;
        let mut para = None;
        let mut plain = 0;
        let mut total = 0;
        for _ in 0..8192 {
            match scan.next()? {
                Token::Tag { key, end, .. } => match key.as_str() {
                    "h1" => in_title = !end,
                    "a" => {
                        link = !end;
                        if link {
                            links += 1;
                        }
                    }
                    "p" => {
                        if end {
                            para = None;
                        } else {
                            para = Some(scan.clone());
                            total = 0;
                            plain = 0;
                        }
                    }
                    _ => (),
                },
                Token::Text(value) => {
                    let text = value.trim();
                    if in_title && !text.is_empty() && title.is_none() && text.len() <= 256 {
                        title = Some(text);
                    }
                    if para.is_some() {
                        total += text.len();
                        if !link {
                            plain += text.len();
                        }
                        if total >= 70 && plain >= 24 {
                            if links < 8 || title.is_none() {
                                return None;
                            }
                            *self = para?;
                            return title;
                        }
                    }
                }
            }
        }
        None
    }

    pub fn reading(input: &'a str) -> Self {
        let mut scan = Self::new(input);
        let mut article = None;
        let mut count = 0;

        while let Some(token) = scan.next() {
            let Token::Tag {
                key,
                attrs,
                end: false,
            } = token
            else {
                continue;
            };
            if key == "main"
                || attrs
                    .get("role")
                    .is_some_and(|s| s.eq_ignore_ascii_case("main"))
            {
                scan.scope = Some((key, 1));
                scan.reading = true;
                return scan;
            }
            if key == "article" {
                count += 1;
                if count == 1 {
                    article = Some((scan.rest, key));
                }
            }
        }
        let mut result = Self::new(input);
        if let Some((rest, key)) = article.filter(|_| count == 1) {
            result.rest = rest;
            result.scope = Some((key, 1));
        }
        result.reading = true;
        result
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.rest.is_empty() {
            if !self.rest.starts_with('<') {
                let n = self.rest.find('<').unwrap_or(self.rest.len());
                let (before, tail) = self.rest.split_at(n);
                self.rest = tail;
                if self.hidden.is_none() {
                    return Some(Token::Text(before));
                }
                continue;
            }
            let tail = &self.rest[1..];
            if let Some(comment) = tail.strip_prefix("!--") {
                self.rest = comment.split_once("-->").map_or("", |(_, rest)| rest);
                continue;
            }
            if !tail
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'))
            {
                self.rest = tail;
                if self.hidden.is_none() {
                    return Some(Token::Text("<"));
                }
                continue;
            }
            let Some(n) = tag_end(tail) else {
                self.rest = "";
                return None;
            };
            let raw = &tail[..n];
            self.rest = &tail[n + 1..];
            let end = raw.starts_with('/');
            let tag = raw.strip_prefix('/').unwrap_or(raw);
            let stop = tag
                .find(|c: char| c == '/' || c.is_ascii_whitespace())
                .unwrap_or(tag.len());
            if stop == 0 || stop > 32 {
                continue;
            }
            let key = tag[..stop].to_ascii_lowercase();

            if !end
                && matches!(
                    key.as_str(),
                    "script" | "style" | "iframe" | "textarea" | "xmp" | "noembed"
                )
            {
                self.rest = after_raw_text(self.rest, &key);
                continue;
            }
            if let Some((hidden, depth)) = &mut self.hidden {
                if *hidden == key {
                    if end {
                        *depth -= 1;
                    } else if !raw.ends_with('/') {
                        *depth += 1;
                    }
                    if *depth == 0 {
                        self.hidden = None;
                    }
                }
                continue;
            }
            let attrs = Attrs(if tag.len() <= 4096 { &tag[stop..] } else { "" });
            let menu = self.reading
                && (matches!(key.as_str(), "nav" | "aside" | "footer" | "dialog")
                    || matches!(
                        key.as_str(),
                        "div" | "ul" | "ol" | "section" | "header" | "table" | "span"
                    ) && (matches!(
                        attrs.get("role"),
                        Some(
                            "navigation"
                                | "complementary"
                                | "menu"
                                | "banner"
                                | "contentinfo"
                                | "search"
                        )
                    ) || attrs
                        .get("aria-hidden")
                        .is_some_and(|v| v.eq_ignore_ascii_case("true"))));
            if menu
                || !self.assets && key == "button"
                || matches!(
                    key.as_str(),
                    "template"
                        | "object"
                        | "svg"
                        | "form"
                        | "select"
                        | "video"
                        | "audio"
                        | "canvas"
                )
            {
                if !end && !raw.ends_with('/') {
                    self.hidden = Some((key, 1));
                }
                continue;
            }
            if !key.as_bytes()[0].is_ascii_alphabetic() {
                continue;
            }
            if let Some((scope, depth)) = &mut self.scope {
                if *scope == key {
                    if end {
                        *depth -= 1;
                    } else if !raw.ends_with('/') {
                        *depth += 1;
                    }
                    if *depth == 0 {
                        self.rest = "";
                        return None;
                    }
                }
            }
            return Some(Token::Tag { key, attrs, end });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_attribute_supplies_a_destination() {
        let attrs = Attrs("data-href='a' disabled title='> href=bad' href=\"ok\" selected");
        assert_eq!(attrs.get("href"), Some("ok"));
        assert_eq!(Attrs("href='a' HREF=b").get("href"), None);
        assert!(Attrs("class='foo result-link item'").class("result-link"));
    }

    #[test]
    fn embedded_data_does_not_create_links() {
        let html="<!-- <a> --><script> if (a < b) '<a>'; </ScRiPt><template><template><a></template><a></template><a title='>' href='/ok'>Done";
        let mut tokens = Tokens::new(html);
        assert!(
            matches!(tokens.next(),Some(Token::Tag{key,attrs,end:false}) if key=="a" && attrs.get("href")==Some("/ok"))
        );
        assert!(matches!(tokens.next(), Some(Token::Text("Done"))));
        assert!(tokens.next().is_none());
    }
}
