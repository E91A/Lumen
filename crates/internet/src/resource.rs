use crate::{address::Url, document, http::Media, Result};
use alloc::{format, string::String, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Document,
    Style,
    Script,
    Fetch,
    Catalog,
    Picture,
}

impl Kind {
    pub fn resource(document: &str, message: &str, scripts: bool) -> Option<(Self, Url)> {
        if message.len() > crate::MAX_REQUEST {
            return None;
        }
        let (op, value) = message.split_once(' ')?;
        let kind = match op {
            "CSS" => Self::Style,
            "STYLE" if scripts => Self::Style,
            "IMAGE" | "ICON" => Self::Picture,
            "SCRIPT" | "MODULE" if scripts => Self::Script,
            "FETCH" if scripts => Self::Fetch,
            _ => return None,
        };
        let page = Url::parse(document)?;
        let url = if kind == Self::Style {
            Url::stylesheet(value)?
        } else {
            Url::parse(value)?
        };
        kind.allows(&page, &url).then_some((kind, url))
    }

    pub fn allows(self, current: &Url, next: &Url) -> bool {
        self == Self::Document || current.host == next.host
    }

    pub fn render(
        self,
        url: &Url,
        data: Vec<u8>,
        mime: Media,
        payload: &mut Vec<u8>,
    ) -> Result<String> {
        let limit = if self == Self::Script {
            crate::http::BODY_LIMIT
        } else {
            160 * 1024
        };
        let failure = "The reply does not match the requested resource.";
        match self {
            Self::Picture | Self::Fetch
                if matches!(
                    mime,
                    Media::Jpeg | Media::Png | Media::Webp | Media::Gif | Media::Svg
                ) =>
            {
                let limit = if self == Self::Picture
                    && matches!(mime, Media::Png | Media::Jpeg | Media::Webp)
                {
                    crate::http::BODY_LIMIT
                } else {
                    120 * 1024
                };
                if data.len() > limit {
                    return Err(failure);
                }
                let media = match mime {
                    Media::Png if data.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
                    Media::Gif if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") => {
                        "image/gif"
                    }
                    Media::Webp
                        if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") =>
                    {
                        "image/webp"
                    }
                    Media::Jpeg if data.starts_with(b"\xff\xd8\xff") => "image/jpeg",
                    Media::Svg
                        if core::str::from_utf8(&data).is_ok_and(|s| {
                            s.trim_start_matches('\u{feff}')
                                .trim_start()
                                .starts_with('<')
                        }) =>
                    {
                        "image/svg+xml"
                    }
                    _ => return Err(failure),
                };
                *payload = data;
                Ok(format!("BINARY\t{media}"))
            }
            Self::Picture => Err(failure),
            Self::Document => {
                if !matches!(
                    mime,
                    Media::Html | Media::Protected(_) | Media::Plain | Media::Restricted
                ) {
                    return Err(failure);
                }
                let text = core::str::from_utf8(&data);

                if !document::is_search(url)
                    && matches!(mime, Media::Html | Media::Protected(_))
                    && data.len() <= crate::http::DOCUMENT_LIMIT
                    && !data.contains(&0)
                    && !data.is_empty()
                {
                    if let Ok(html) = text {
                        if !html
                            .as_bytes()
                            .windows(23)
                            .any(|w| w.eq_ignore_ascii_case(b"content-security-policy"))
                        {
                            *payload = data;
                            return Ok(match mime {
                                Media::Protected(p) => format!(
                                    "PROTECTED\t{}\n{}\t{}\n",
                                    url.full(),
                                    p.flags(),
                                    p.proof()
                                ),
                                _ => format!("HTML\t{}\n", url.full()),
                            });
                        }
                    }
                }
                let preview = match text {
                    Ok(html) => &data[..html.floor_char_boundary(crate::http::BODY_LIMIT)],
                    Err(_) => &data[..data.len().min(crate::http::BODY_LIMIT / 3)],
                };
                Ok(document::render(url, preview, mime != Media::Plain))
            }
            Self::Style if mime != Media::Css => Err(failure),
            Self::Script if mime != Media::Script => Err(failure),
            Self::Fetch if !matches!(mime, Media::Plain | Media::Json) => Err(failure),
            Self::Catalog if mime != Media::Json => Err(failure),
            _ => {
                if data.len() > limit || data.contains(&0) {
                    return Err(failure);
                }
                let text = core::str::from_utf8(&data).map_err(|_| failure)?;
                if self == Self::Fetch && mime == Media::Json {
                    Ok(format!("RESOURCE\t1\tapplication/json\n{text}"))
                } else {
                    Ok(format!("RESOURCE\t1\n{text}"))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    const BASE: &str = "https://Example.org/photos";

    #[test]
    fn requests_and_redirects_preserve_origin() {
        let current = Url::parse(BASE).unwrap();
        let cdn = Url::parse("https://cdn.example.org/file").unwrap();
        assert!(Kind::resource(BASE, "CSS https://example.org/a.css", false).is_some());
        assert!(Kind::resource(BASE, "SCRIPT https://example.org/a.js", true).is_some());
        assert!(Kind::resource(BASE, "IMAGE https://example.org/a.png", false).is_some());
        assert!(Kind::resource(BASE, "ICON https://example.org/a.svg", false).is_some());
        assert!(Kind::resource(BASE, "ICON https://other.example.org/a.svg", false).is_none());
        assert!(Kind::resource(BASE, "IMAGE https://cdn.example.org/a.png", true).is_none());
        assert!(!Kind::Picture.allows(&current, &cdn));
        assert!(Kind::resource(BASE, "FETCH https://example.org:443/a", true).is_some());
        for command in [
            "FETCH https://example.org/a",
            "SCRIPT https://example.org/a.js",
            "CSS http://example.org/a",
            "CSS https://cdn.example.org/a",
            "CSS https://example.org.evil.org/a",
            "CSS https://example.org:444/a",
            "CSS https://127.0.0.1/",
            "CSS https://example.org/\\a",
            "GET https://example.org/",
            "ON",
            "OFF",
        ] {
            assert!(Kind::resource(BASE, command, false).is_none());
        }
        assert!(!Kind::Script.allows(&current, &cdn));
        assert!(Kind::Document.allows(&current, &cdn));
    }

    #[test]
    fn large_stylesheet_queries_remain_same_origin_and_cannot_be_navigated() {
        let start = "https://example.org/theme?modules=";
        let long = format!(
            "{start}{}",
            "a".repeat(crate::address::STYLE_URL - start.len())
        );
        let style = format!("CSS {long}");
        assert_eq!(style.len(), crate::MAX_REQUEST);
        assert!(Kind::resource(BASE, &style, false).is_some());
        assert!(Kind::resource(BASE, &format!("{style}a"), false).is_none());
        assert!(Kind::resource(BASE, &style.replace("example.org", "cdn.org"), true).is_none());
        assert!(Kind::resource(BASE, &format!("CSS {}\n", &long[..700]), true).is_none());
        assert!(Url::parse(&long).is_none());
        for command in ["FETCH", "IMAGE", "SCRIPT"] {
            assert!(Kind::resource(BASE, &format!("{command} {}", &long[..600]), true).is_none());
        }
    }

    #[test]
    fn large_html_moves_once_and_checks_the_entire_policy() {
        let url = Url::parse(BASE).unwrap();
        let data = vec![b'a'; crate::http::DOCUMENT_LIMIT];
        let pointer = data.as_ptr();
        let mut payload = Vec::new();
        let result = Kind::Document
            .render(&url, data, Media::Html, &mut payload)
            .unwrap();
        assert_eq!(result, "HTML\thttps://example.org/photos\n");
        assert_eq!(payload.as_ptr(), pointer);
        assert_eq!(payload.len(), crate::http::DOCUMENT_LIMIT);
        let mut data = core::mem::take(&mut payload);
        data.truncate(data.len() - 64);
        data.extend_from_slice(b"<meta http-equiv='Content-Security-Policy'>");
        let text = Kind::Document
            .render(&url, data, Media::Html, &mut payload)
            .unwrap();
        assert!(text.starts_with("PAGE\t"));
        assert!(payload.is_empty());
    }

    #[test]
    fn larger_files_are_only_for_direct_still_images() {
        let url = Url::parse(BASE).unwrap();
        let mut payload = Vec::new();
        for (mime, prefix, direct) in [
            (Media::Jpeg, b"\xff\xd8\xff".as_slice(), true),
            (Media::Png, b"\x89PNG\r\n\x1a\n", true),
            (Media::Webp, b"RIFF\0\0\0\0WEBP", true),
            (Media::Gif, b"GIF89a", false),
            (Media::Svg, b"<svg/>", false),
        ] {
            for kind in [Kind::Picture, Kind::Fetch] {
                let limit = if kind == Kind::Picture && direct {
                    crate::http::BODY_LIMIT
                } else {
                    120 * 1024
                };
                for extra in [0, 1] {
                    let mut data = vec![b' '; limit + extra];
                    data[..prefix.len()].copy_from_slice(prefix);
                    let result = kind.render(&url, data, mime, &mut payload);
                    assert_eq!(result.is_ok(), extra == 0);
                    assert_eq!(payload.len(), if extra == 0 { limit } else { 0 });
                    payload.clear();
                }
            }
        }
    }

    #[test]
    fn typed_images_move_to_the_visitor_without_recoding_or_text_fallback() {
        let url = Url::parse(BASE).unwrap();
        for kind in [Kind::Picture, Kind::Fetch] {
            let mut payload = Vec::new();
            for (mime, bytes, expected) in [
                (Media::Jpeg, b"\xff\xd8\xff\0".as_slice(), "image/jpeg"),
                (Media::Gif, b"GIF87a", "image/gif"),
                (Media::Gif, b"GIF89a", "image/gif"),
                (Media::Webp, b"RIFF\x04\0\0\0WEBP", "image/webp"),
                (Media::Png, b"\x89PNG\r\n\x1a\n\0", "image/png"),
                (Media::Svg, b"<svg/>", "image/svg+xml"),
            ] {
                let body = bytes.to_vec();
                let address = body.as_ptr();
                assert_eq!(
                    kind.render(&url, body, mime, &mut payload).unwrap(),
                    format!("BINARY\t{expected}")
                );
                assert_eq!(payload.as_ptr(), address);
                assert_eq!(payload.as_slice(), bytes);
                payload.clear();
            }
            assert!(kind
                .render(&url, vec![0; 120 * 1024 + 1], Media::Jpeg, &mut payload)
                .is_err());
            assert!(kind
                .render(&url, b"GIF83c".to_vec(), Media::Gif, &mut payload)
                .is_err());
            assert!(kind
                .render(
                    &url,
                    b"RIFF\x04\0\0\0WAVE".to_vec(),
                    Media::Webp,
                    &mut payload
                )
                .is_err());
            assert!(kind
                .render(&url, b"<svg/>".to_vec(), Media::Jpeg, &mut payload)
                .is_err());
            assert!(payload.is_empty());
        }
    }

    #[test]
    fn content_type_and_policy_are_enforced_before_script_execution() {
        let url = Url::parse(BASE).unwrap();
        let run =
            |kind: Kind, mime, body: &[u8]| kind.render(&url, body.to_vec(), mime, &mut Vec::new());
        assert!(run(Kind::Script, Media::Plain, b"doSomething()").is_err());
        assert!(run(Kind::Picture, Media::Svg, b"<svg/>").is_ok());
        assert!(run(Kind::Picture, Media::Svg, b"\xff\xd8\xff").is_err());
        assert!(run(Kind::Picture, Media::Plain, b"abc").is_err());
        assert!(run(Kind::Picture, Media::Png, b"<svg>").is_err());
        assert!(run(Kind::Picture, Media::Jpeg, b"\x89PNG\r\n\x1a\n").is_err());
        assert_eq!(
            run(Kind::Picture, Media::Jpeg, b"\xff\xd8\xff").unwrap(),
            "BINARY\timage/jpeg"
        );
        assert!(run(Kind::Picture, Media::Png, &vec![0; 120 * 1024 + 1]).is_err());
        assert!(run(Kind::Style, Media::Html, b"html{}").is_err());
        assert_eq!(
            run(Kind::Fetch, Media::Json, b"{}").unwrap(),
            "RESOURCE\t1\tapplication/json\n{}"
        );
        assert_eq!(
            run(Kind::Fetch, Media::Plain, b"{}").unwrap(),
            "RESOURCE\t1\n{}"
        );
        assert!(run(Kind::Document, Media::Html, b"<p>Hi")
            .unwrap()
            .starts_with("HTML\t"));
        let p = crate::Protection::compile("example.org", "default-src 'self'").unwrap();
        assert_eq!(
            run(Kind::Document, Media::Protected(p), b"<p>Hi").unwrap(),
            "PROTECTED\thttps://example.org/photos\n297\t\n"
        );
        assert!(run(
            Kind::Document,
            Media::Html,
            &vec![b'a'; crate::http::BODY_LIMIT]
        )
        .unwrap()
        .starts_with("HTML\t"));
        assert!(run(
            Kind::Document,
            Media::Html,
            &vec![b'a'; crate::http::DOCUMENT_LIMIT + 1]
        )
        .unwrap()
        .starts_with("PAGE\t"));
        assert!(run(
            Kind::Document,
            Media::Html,
            b"<meta http-equiv='Content-Security-Policy'><p>OK"
        )
        .unwrap()
        .starts_with("PAGE\t"));
        assert!(run(
            Kind::Document,
            Media::Restricted,
            b"<script>bad()</script><p>OK"
        )
        .unwrap()
        .starts_with("PAGE\t"));
        assert!(run(
            Kind::Script,
            Media::Script,
            &vec![b'a'; crate::http::BODY_LIMIT]
        )
        .is_ok());
        assert!(run(
            Kind::Script,
            Media::Script,
            &vec![b'a'; crate::http::BODY_LIMIT + 1]
        )
        .is_err());
        assert!(run(Kind::Fetch, Media::Json, &vec![b'a'; 160 * 1024 + 1]).is_err());
        assert!(run(Kind::Style, Media::Css, &vec![b'a'; 160 * 1024 + 1]).is_err());
    }
}
