use super::{Kind, Url};
use crate::{
    address::MAX_URL,
    document::markup::{Attrs, Token, Tokens},
};
use alloc::{borrow::Cow, format};

const LIMIT: usize = 24;
const ICON_DEPTH: usize = 4;

#[derive(Clone, Copy, Default)]
struct Link {
    start: u32,
    len: u16,
    thumbnail: bool,
}

#[derive(Clone, Copy, Default)]
struct List {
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

pub(super) fn effective(header: &str, kind: Kind) -> Option<&str> {
    match kind {
        Kind::Style => rule(header, "style-src-elem").or_else(|| rule(header, "style-src")),
        Kind::Picture => rule(header, "img-src"),
        _ => return None,
    }
    .or_else(|| rule(header, "default-src"))
}

pub(super) fn unrestricted(header: &str, kind: Kind) -> bool {
    effective(header, kind).is_none_or(|part| {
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
    if matches!(query.len(), 10 | 13)
        && query.starts_with(['1', '2'])
        && query.bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }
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

pub(super) fn sheet(value: &str) -> bool {
    let (path, query) = value
        .split_once('?')
        .map_or((value, None), |(p, q)| (p, Some(q)));
    path.ends_with(".css") && safe_path(path) && query.is_none_or(safe_version)
}

pub(super) fn picture(path: &str) -> bool {
    safe_path(path)
        && path
            .rsplit_once('.')
            .is_some_and(|(_, ext)| matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "svg"))
}

fn declared_size(attrs: Attrs<'_>, axis: &str) -> bool {
    attrs
        .get(axis)
        .and_then(|v| v.trim().parse::<u16>().ok())
        .is_some_and(|n| (16..=8192).contains(&n))
}

fn icon_box(attrs: Attrs<'_>) -> bool {
    let Some(style) = attrs.get("style").filter(|s| s.len() <= 96) else {
        return false;
    };
    let mut size = [None; 2];
    for pair in style.split(';').map(str::trim).filter(|v| !v.is_empty()) {
        let Some((key, value)) = pair.split_once(':') else {
            return false;
        };
        let slot = match key.trim() {
            "width" => &mut size[0],
            "height" => &mut size[1],
            _ => return false,
        };
        let Some(px) = value
            .trim()
            .strip_suffix("px")
            .and_then(|v| v.parse::<u8>().ok())
        else {
            return false;
        };
        if !(16..=128).contains(&px) || slot.replace(px).is_some() {
            return false;
        }
    }
    size[0].is_some() && size[0] == size[1]
}

fn fitted(attrs: Attrs<'_>) -> bool {
    attrs.get("width").is_none()
        && attrs.get("height").is_none()
        && attrs.get("style").is_some_and(|style| {
            style
                .trim()
                .trim_end_matches(';')
                .split_once(':')
                .is_some_and(|(key, value)| {
                    key.trim() == "object-fit" && matches!(value.trim(), "cover" | "contain")
                })
        })
}

fn wrapped_icon(attrs: Attrs<'_>, wrappers: &[Option<Attrs<'_>>]) -> bool {
    fitted(attrs)
        && attrs
            .get("alt")
            .is_some_and(|s| (1..=64).contains(&s.trim().len()))
        && wrappers.iter().flatten().copied().any(icon_box)
}

pub(super) fn thumbnail_path(path: &str) -> bool {
    path.strip_prefix('/')
        .and_then(|path| path.split_once('/'))
        .is_some_and(|(directory, name)| {
            matches!(directory, "img" | "images" | "icons" | "assets")
                && name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| matches!(ext, "webp" | "png" | "jpeg" | "jpg"))
                && safe_path(name)
        })
}

fn source<'a>(
    key: &str,
    attrs: Attrs<'a>,
    wrappers: &[Option<Attrs<'_>>],
    in_picture: bool,
) -> Option<(Kind, &'a str, bool)> {
    if !matches!(key, "link" | "img") {
        return None;
    }
    if attrs
        .get("crossorigin")
        .is_some_and(|v| !v.is_empty() && !v.eq_ignore_ascii_case("anonymous"))
    {
        return None;
    }
    if key == "img" {
        let src = attrs.get("src")?.trim();
        if declared_size(attrs, "width") && declared_size(attrs, "height")
            || src.ends_with(".svg") && wrapped_icon(attrs, wrappers)
        {
            return Some((Kind::Picture, src, false));
        }
        return (in_picture
            && src.len() <= 256
            && fitted(attrs)
            && attrs.get("alt") == Some("")
            && attrs.get("srcset").is_none()
            && attrs.get("decoding") == Some("async"))
        .then_some((Kind::Picture, src, true));
    }
    if !attrs.get("rel")?.trim().eq_ignore_ascii_case("stylesheet")
        || attrs
            .get("type")
            .is_some_and(|v| !v.is_empty() && !v.trim().eq_ignore_ascii_case("text/css"))
    {
        return None;
    }
    Some((Kind::Style, attrs.get("href")?.trim(), false))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Links {
    styles: List,
    pictures: List,
}

impl Links {
    pub fn present(&self) -> bool {
        self.styles.count != 0 || self.images()
    }

    pub fn images(&self) -> bool {
        self.pictures.urls[..usize::from(self.pictures.count)]
            .iter()
            .any(|entry| !entry.thumbnail)
    }

    pub fn thumbnail(&self, html: &[u8], value: &str) -> bool {
        self.pictures.matches(html, value, true)
    }

    pub fn matches(&self, html: &[u8], kind: Kind, value: &str) -> bool {
        match kind {
            Kind::Style => self.styles.matches(html, value, false),
            Kind::Picture => self.pictures.matches(html, value, false),
            _ => false,
        }
    }

    pub fn collect(html: &str, host: &str, permitted: impl Fn(Kind, &str) -> bool) -> Self {
        let mut result = Self::default();
        if !html.contains("//") {
            return result;
        }
        let mut wrappers = [None; ICON_DEPTH];
        let mut in_picture = false;
        for token in Tokens::assets(html).take(8192) {
            let candidate = match token {
                Token::Text(value) if value.trim().is_empty() => continue,
                Token::Tag {
                    key,
                    attrs,
                    end: false,
                } if matches!(key.as_str(), "div" | "span" | "picture") => {
                    in_picture = key == "picture";
                    wrappers.rotate_right(1);
                    wrappers[0] = Some(attrs);
                    continue;
                }
                Token::Tag {
                    key,
                    attrs,
                    end: false,
                } => source(&key, attrs, &wrappers, in_picture),
                _ => None,
            };
            wrappers.fill(None);
            in_picture = false;
            let Some((kind, raw, thumbnail)) = candidate else {
                continue;
            };
            let list = if kind == Kind::Picture {
                &mut result.pictures
            } else {
                &mut result.styles
            };
            if usize::from(list.count) == LIMIT {
                continue;
            }
            let Some(href) = absolute(raw) else {
                continue;
            };
            if href.len() > MAX_URL {
                continue;
            }
            let Some(url) = Url::parse(&href) else {
                continue;
            };
            let allowed = if thumbnail {
                thumbnail_path(&url.path)
            } else if kind == Kind::Picture {
                picture(&url.path)
            } else {
                sheet(&url.path)
            };
            if !allowed || host == url.host || !permitted(kind, &url.host) || url.full() != href {
                continue;
            }
            let Some(start) = (raw.as_ptr() as usize).checked_sub(html.as_ptr() as usize) else {
                continue;
            };
            let Ok(start) = u32::try_from(start) else {
                continue;
            };
            list.urls[usize::from(list.count)] = Link {
                start,
                len: raw.len() as u16,
                thumbnail,
            };
            list.count += 1;
        }
        result
    }
}

impl List {
    fn matches(&self, html: &[u8], value: &str, thumbnail: bool) -> bool {
        self.urls[..usize::from(self.count)].iter().any(|e| {
            if e.thumbnail != thumbnail {
                return false;
            }
            let start = e.start as usize;
            html.get(start..start.saturating_add(usize::from(e.len)))
                .and_then(|b| core::str::from_utf8(b).ok())
                .and_then(absolute)
                .is_some_and(|url| url == value)
        })
    }
}
