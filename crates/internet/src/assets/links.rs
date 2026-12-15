use super::Url;
use crate::{
    address::MAX_URL,
    document::markup::{Token, Tokens},
};
use alloc::{borrow::Cow, format};

const LIMIT: usize = 24;

#[derive(Clone, Copy, Default)]
struct Link {
    start: u32,
    len: u16,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Stylesheets {
    urls: [Link; LIMIT],
    count: u8,
}

fn rule<'a>(header: &'a str, needle: &str) -> Option<&'a str> {
    header.split(';').find(|part| {
        part.split_ascii_whitespace()
            .next()
            .is_some_and(|v| v.eq_ignore_ascii_case(needle))
    })
}

pub(super) fn unrestricted(header: &str) -> bool {
    rule(header, "style-src-elem")
        .or_else(|| rule(header, "style-src"))
        .or_else(|| rule(header, "default-src"))
        .is_none_or(|part| {
            part.split_ascii_whitespace()
                .skip(1)
                .any(|s| s == "*" || s.eq_ignore_ascii_case("https:"))
        })
}

fn absolute(raw: &str) -> Option<Cow<'_, str>> {
    if raw.len() > 512 {
        return None;
    }
    let url = if raw.starts_with("//") {
        Cow::Owned(format!("https:{raw}"))
    } else if raw.starts_with("https://") {
        Cow::Borrowed(raw)
    } else {
        return None;
    };
    if url.contains("&amp;") {
        Some(Cow::Owned(url.replace("&amp;", "&")))
    } else {
        Some(url)
    }
}

pub(super) fn safe_path(path: &str) -> bool {
    path.bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'/' | b'.' | b'_' | b'~' | b','))
        && !path.split('/').any(|p| p == "." || p == "..")
}

fn safe_version(query: &str) -> bool {
    let mut keys = 0u8;
    for field in query.split('&') {
        let Some((name, value)) = field.split_once('=') else {
            return false;
        };
        let bit = match name {
            "v" | "ver" | "version" | "build" | "rev" => 1,
            "l" | "lang" | "locale" => 2,
            "cdn" | "_cdn" => 4,
            _ => return false,
        };
        if keys & bit != 0
            || value.is_empty()
            || value.len() > 32
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return false;
        }
        keys |= bit;
    }
    keys & 1 != 0
}

pub(super) fn path(value: &str) -> bool {
    let (path, query) = value
        .split_once('?')
        .map_or((value, None), |(p, q)| (p, Some(q)));
    path.ends_with(".css") && safe_path(path) && query.is_none_or(safe_version)
}

impl Stylesheets {
    pub fn present(&self) -> bool {
        self.count != 0
    }

    pub fn collect(html: &str, host: &str, permitted: impl Fn(&str) -> bool) -> Self {
        let mut result = Self::default();
        if !html.contains(".css") || !html.contains("//") {
            return result;
        }
        for token in Tokens::new(html).take(8192) {
            let Token::Tag {
                key,
                attrs,
                end: false,
            } = token
            else {
                continue;
            };
            if key != "link" {
                continue;
            }
            let Some(rel) = attrs.get("rel") else {
                continue;
            };
            if !rel.trim().eq_ignore_ascii_case("stylesheet")
                || attrs
                    .get("type")
                    .is_some_and(|v| !v.is_empty() && !v.trim().eq_ignore_ascii_case("text/css"))
                || attrs
                    .get("crossorigin")
                    .is_some_and(|v| !v.is_empty() && !v.eq_ignore_ascii_case("anonymous"))
            {
                continue;
            }
            let Some(raw) = attrs.get("href").map(str::trim) else {
                continue;
            };
            let Some(href) = absolute(raw) else {
                continue;
            };
            if href.len() > MAX_URL {
                continue;
            }
            let Some(url) = Url::parse(&href) else {
                continue;
            };
            if host == url.host || !permitted(&url.host) || url.full() != href || !path(&url.path) {
                continue;
            }
            let Some(start) = (raw.as_ptr() as usize).checked_sub(html.as_ptr() as usize) else {
                continue;
            };
            let Ok(start) = u32::try_from(start) else {
                continue;
            };
            result.urls[usize::from(result.count)] = Link {
                start,
                len: raw.len() as u16,
            };
            result.count += 1;
            if usize::from(result.count) == LIMIT {
                break;
            }
        }
        result
    }

    pub fn matches(&self, html: &[u8], value: &str) -> bool {
        self.urls[..usize::from(self.count)].iter().any(|e| {
            let start = e.start as usize;
            html.get(start..start.saturating_add(usize::from(e.len)))
                .and_then(|b| core::str::from_utf8(b).ok())
                .and_then(absolute)
                .is_some_and(|url| url == value)
        })
    }
}
