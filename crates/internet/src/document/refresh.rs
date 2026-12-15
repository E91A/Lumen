use super::markup::{tag_end, Attrs};
use super::Url;

const LIMIT: usize = 4096;

pub(super) fn alternate(base: &Url, content: &str) -> Option<Url> {
    let (delay, target) = content.split_once(';')?;
    let (key, value) = target.trim_ascii().split_once('=')?;
    if delay.trim_ascii() != "0" || !key.trim_ascii().eq_ignore_ascii_case("url") {
        return None;
    }
    let raw = value.trim_ascii();
    let path = match raw.as_bytes().first()? {
        b'"' | b'\'' => raw[1..].strip_suffix(raw.as_bytes()[0] as char)?,
        _ => raw,
    };
    if !path.starts_with('/') || path.starts_with("//") || path.contains(['\'', '"']) {
        return None;
    }
    let link = base.join(&path.replace("&amp;", "&"))?;
    (link.host == base.host && link.path != base.path).then_some(link)
}

pub(crate) fn immediate(base: &Url, input: &[u8]) -> Option<Url> {
    if input.len() > LIMIT || !input.is_ascii() {
        return None;
    }
    let mut rest = core::str::from_utf8(input).ok()?.trim_ascii();
    let mut target = None;
    let mut closed = false;
    while !rest.is_empty() {
        let start = rest.strip_prefix('<')?;
        let end = tag_end(start)?;
        let tag = start[..end].trim_ascii_end();
        rest = start[end + 1..].trim_ascii_start();
        if ["!doctype html", "html", "head"]
            .iter()
            .any(|name| tag.eq_ignore_ascii_case(name))
            && !closed
        {
            continue;
        }
        if ["/head", "body", "/body", "/html"]
            .iter()
            .any(|name| tag.eq_ignore_ascii_case(name))
        {
            closed = true;
            continue;
        }
        if closed
            || !tag.get(..4)?.eq_ignore_ascii_case("meta")
            || !tag.as_bytes().get(4)?.is_ascii_whitespace()
        {
            return None;
        }
        let attrs = Attrs(&tag[4..]);
        if attrs
            .get("charset")
            .is_some_and(|c| c.eq_ignore_ascii_case("utf-8"))
            && attrs.get("content").is_none()
        {
            continue;
        }
        if target.is_some() || !attrs.get("http-equiv")?.eq_ignore_ascii_case("refresh") {
            return None;
        }
        target = Some(alternate(base, attrs.get("content")?)?);
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    #[test]
    fn only_a_standalone_immediate_root_relative_refresh_can_start_navigation() {
        let base = Url::parse("https://example.org/").unwrap();
        let data = br#"<!DOCTYPE html>
<head>
<meta charset="utf-8">
<meta http-equiv="Refresh" content="0; url='/projects'">
</head>"#;
        assert_eq!(immediate(&base, data), base.join("/projects"));
        let data = b"<meta http-equiv=refresh content=0;url=/home/>";
        assert_eq!(immediate(&base, data), base.join("/home/"));
        let data = br#"<html><HEAD><meta content='0 ; Url = "/home?x=1&amp;y=2"' http-equiv="refresh" /></HEAD><body></body></html>"#;
        assert_eq!(immediate(&base, data), base.join("/home?x=1&y=2"));
        for value in [
            "0",
            "10;url=/home",
            "0;url=//example.net",
            "0;url=http://example.org",
            "0;url=javascript:alert(1)",
            "0;url=/",
            "0;url=/'",
            "0;url='/home",
            "0;url=/h'ome",
            "0;url=/\\bad",
            "0;url=/a b",
            "0;/other",
        ] {
            let input = format!(r#"<meta http-equiv=refresh content="{value}">"#);
            assert!(immediate(&base, input.as_bytes()).is_none(), "{value}");
        }
    }

    #[test]
    fn normal_pages_and_inert_markup_never_trigger_an_automatic_visit() {
        let base = Url::parse("https://example.org/").unwrap();
        let meta = r#"<meta http-equiv="refresh" content="0; url=/other">"#;
        for (prefix, suffix) in [
            ("<!--", "-->"),
            ("<script>", "</script>"),
            ("<template>", "</template>"),
            ("<noscript>", "</noscript>"),
            ("<title>", "</title>"),
            ("<body>", "</body>"),
            ("<base href='https://example.net'>", ""),
            ("", "Read my article"),
            ("", "<p>Continue</p>"),
            ("", "<script>run()</script>"),
            ("", meta),
            (
                "<meta http-equiv='content-security-policy' content='sandbox'>",
                "",
            ),
            ("</head>", ""),
            ("", "<meta"),
            ("", "<style>body{color:red}</style>"),
        ] {
            let input = format!("{prefix}{meta}{suffix}");
            assert!(immediate(&base, input.as_bytes()).is_none(), "{input}");
        }
        let huge = format!("{meta}{}", " ".repeat(LIMIT));
        assert!(immediate(&base, huge.as_bytes()).is_none());
    }
}
