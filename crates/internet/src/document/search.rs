use super::{
    markup::{Token, Tokens},
    Document, Url, LIMIT,
};
use alloc::{format, string::String, vec::Vec};

pub(super) fn provider(url: &Url) -> bool {
    url.host == "lite.duckduckgo.com" && url.path.split('?').next() == Some("/lite/")
}

fn decode(input: &str) -> Option<Url> {
    if input.len() > 3 * super::MAX_URL {
        return None;
    }
    let mut bytes = Vec::with_capacity(input.len().min(super::MAX_URL));
    let mut iter = input.bytes();
    while let Some(b) = iter.next() {
        if bytes.len() == super::MAX_URL {
            return None;
        }
        bytes.push(match b {
            b'%' => {
                let high = (iter.next()? as char).to_digit(16)?;
                let low = (iter.next()? as char).to_digit(16)?;
                (high * 16 + low) as u8
            }
            b'+' => b' ',
            _ => b,
        });
    }
    Url::parse(core::str::from_utf8(&bytes).ok()?)
}

pub(super) fn destination(base: &Url, input: &str) -> Option<Url> {
    let href = input.trim().replace("&amp;", "&");
    if provider(base) {
        let query = href
            .strip_prefix("//duckduckgo.com/l/?")
            .or_else(|| href.strip_prefix("https://duckduckgo.com/l/?"));
        if let Some(query) = query {
            let mut candidates = query.split('&').filter_map(|s| s.strip_prefix("uddg="));
            let value = candidates.next()?;
            if candidates.next().is_some() {
                return None;
            }
            return decode(value);
        }
    }
    base.link(&href)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    None,
    Title,
    Link,
    Snippet,
}

pub(super) fn results(base: &Url, html: &str) -> Option<String> {
    let mut doc = Document::new(base);
    let mut field = Field::None;
    let mut total = 0;
    let mut snippet_allowed = false;
    for token in Tokens::new(html) {
        if doc.result.len() >= LIMIT - 24 || doc.records >= super::ROW_LIMIT {
            break;
        }
        match token {
            Token::Text(value) if field != Field::None => doc.emit(value, true),
            Token::Tag { key, attrs, end } => match (key.as_str(), end) {
                ("title", false) if total == 0 && field == Field::None => {
                    doc.heading = true;
                    field = Field::Title;
                }
                ("title", true) if field == Field::Title => {
                    doc.flush();
                    doc.heading = false;
                    field = Field::None;
                }
                ("a", false) if field == Field::None && attrs.class("result-link") => {
                    snippet_allowed = false;
                    if let Some(target) = attrs.get("href").and_then(|href| destination(base, href))
                    {
                        doc.link = Some(target);
                        field = Field::Link;
                    }
                }
                ("a", true) if field == Field::Link => {
                    let before = doc.records;
                    doc.flush();
                    if let Some(target) = doc.link.take().filter(|_| doc.records > before) {
                        doc.record(&format!("D\t{}\n", target.host));
                        total += 1;
                        snippet_allowed = true;
                    }
                    field = Field::None;
                }
                ("td", false)
                    if snippet_allowed && field == Field::None && attrs.class("result-snippet") =>
                {
                    field = Field::Snippet;
                    snippet_allowed = false;
                }
                ("td", true) if field == Field::Snippet => {
                    doc.flush();
                    field = Field::None;
                }
                _ => (),
            },
            _ => (),
        }
    }
    (total != 0).then_some(doc.result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_links_show_the_actual_host_and_no_tracking_redirect() {
        let base = Url::parse("https://lite.duckduckgo.com/lite/?q=example").unwrap();
        let data = r#"<title>Example results</title><form><input>filters</form>
            <a href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.example.org%2Fa%3Fq%3Dc%252B%26k%3D1&amp;rut=abc" class='result-link'><b>A</b> &amp; B</a>
            <td class='result-snippet'>the <b>next</b> page</td><span class='link-text'>untrusted.org</span>"#;
        let page = results(&base, data).unwrap();
        assert_eq!(page,"PAGE\thttps://lite.duckduckgo.com/lite/?q=example\nH\tExample results\nL\thttps://www.example.org/a?q=c%2B&k=1\tA & B\nD\twww.example.org\nP\tthe next page\n");
        assert!(results(&base, "<p>No results</p>").is_none());
    }

    #[test]
    fn malformed_or_unsafe_wrapped_urls_fail_closed() {
        let base = Url::parse("https://lite.duckduckgo.com/lite/?q=test").unwrap();
        for bad in [
            "http%3A%2F%2Fwww.iana.org",
            "javascript:run()",
            "https://user@example.com/",
            "https://127.0.0.1/",
            "https://a.org/%09",
            "https://x.org/%zz",
            "https://x.org/%",
            "https://example.org/&uddg=https://other.org/",
            "https%253A%252F%252Fx.org",
        ] {
            assert!(
                destination(&base, &format!("//duckduckgo.com/l/?uddg={bad}")).is_none(),
                "{bad}"
            );
        }
        let other = Url::parse("https://www.iana.org/").unwrap();
        assert_eq!(
            destination(&other, "//duckduckgo.com/l/?uddg=https://other.org/")
                .unwrap()
                .host,
            "duckduckgo.com"
        );
    }
}
