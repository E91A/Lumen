use super::{Address, App, Desktop, PageSource};
use core::fmt::Write;

const TERMS: [&str; 8] = [
    "q", "s", "query", "search", "text", "keyword", "keywords", "term",
];
const CONTEXT: [&str; 6] = ["lang", "language", "family", "go", "hl", "locale"];

fn valid_term(value: &str) -> bool {
    let mut bytes = value.bytes();
    let mut content = false;
    while let Some(b) = bytes.next() {
        match b {
            b'+' => (),
            b'%' => {
                let Some(a) = bytes.next().and_then(|b| (b as char).to_digit(16)) else {
                    return false;
                };
                let Some(b) = bytes.next().and_then(|b| (b as char).to_digit(16)) else {
                    return false;
                };
                let byte = (a * 16 + b) as u8;
                if byte.is_ascii_control() {
                    return false;
                }
                content |= byte != b' ';
            }
            b'*' | b'-' | b'.' | b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => content = true,
            _ => return false,
        }
    }
    content
}

fn target(document: &str, input: &str) -> Option<Address> {
    let host = document
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    if host.is_empty() || host.contains(['@', ':']) || input.len() > 480 {
        return None;
    }
    let (path, params) = input.split_once('?')?;
    if !path.starts_with('/')
        || path.starts_with("//")
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-~.".contains(&b))
        || path.split('/').any(|p| matches!(p, "." | ".."))
    {
        return None;
    }
    let mut seen = 0u8;
    let mut term = false;
    for pair in params.split('&') {
        let (key, value) = pair.split_once('=')?;
        if TERMS.iter().any(|k| key.eq_ignore_ascii_case(k))
            || key.eq_ignore_ascii_case("search_query")
        {
            if term || !valid_term(value) {
                return None;
            }
            term = true;
        } else {
            let flag = 1u8 << CONTEXT.iter().position(|k| key.eq_ignore_ascii_case(k))?;
            if seen & flag != 0
                || value.len() > 32
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return None;
            }
            seen |= flag;
        }
    }
    if !term {
        return None;
    }
    let mut url = Address::new();
    write!(url, "https://{host}{input}").ok()?;
    Some(url)
}

impl Desktop {
    pub fn web_site_submit(&mut self, relative: &str) -> bool {
        if self.active() != Some(App::Browser) {
            return false;
        }
        let reader = &mut self.reader;
        if !reader.online()
            || !reader.native
            || !reader.interactive.painted
            || reader.waiting
            || !reader.warning.is_empty()
            || reader.entry.focused
        {
            return false;
        }
        if let Some(url) = target(reader.location.as_str(), relative)
            .filter(|_| matches!(reader.interactive.source, Some(PageSource::Remote { .. })))
        {
            reader.navigate(url.as_str(), true);
        } else {
            reader.interactive.form_blocked = true;
        }
        self.invalidate(App::Browser);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = "https://www.example.org/start?other=value";

    #[test]
    fn search_must_stay_on_the_committed_origin() {
        let path = "/wiki/find.php?search=%C3%A9t%C3%A9+%26+pie&language=fr&go=Go";
        assert_eq!(
            target(PAGE, path).unwrap().as_str(),
            std::format!("https://www.example.org{path}")
        );
        assert_eq!(
            target(PAGE, "/?q=a+b").unwrap().as_str(),
            "https://www.example.org/?q=a+b"
        );
        assert!(target("lumen://home", "/find?q=abc").is_none());
        for v in [
            "https://other.example/?q=a",
            "//other.example/?q=a",
            "/\\x?q=a",
            "/search?q=a#x",
            "/search?name=a",
            "/search?q=+%20",
            "/search?q=%00",
            "/search?q=%0d",
            "/search?q=%A",
            "/x?q=a&search=b",
            "/x?q=a&token=secret",
            "/x?language=en&lang=en",
            "/x?q=a&language=fr&Language=ru",
            "/search?q=a&password=test",
            "/search?q=test&type=login",
            "/x?q=a\n",
            "/../x?q=a",
        ] {
            assert!(target(PAGE, v).is_none(), "{v}");
        }
        assert!(target(PAGE, &std::format!("/find?q={}", "q".repeat(459))).is_none());
    }
}
