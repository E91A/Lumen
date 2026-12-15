mod links;

use crate::{address::Url, resource::Kind};
use alloc::{format, string::String};

#[derive(Clone, Copy)]
struct Host {
    bytes: [u8; 96],
    length: u8,
    wildcard: bool,
    style: bool,
    script: bool,
}

impl Host {
    const EMPTY: Self = Self {
        bytes: [0; 96],
        length: 0,
        wildcard: false,
        style: false,
        script: false,
    };

    fn new(token: &str) -> Option<Self> {
        let value = token.to_ascii_lowercase();
        let host = value.strip_prefix("https://").unwrap_or(&value);
        let host = host.strip_suffix(":443").unwrap_or(host);
        let wildcard = host.starts_with("*.");
        let host = host.strip_prefix("*.").unwrap_or(host);
        if host.len() > 96
            || !host.contains('.')
            || host.split('.').any(|p| {
                p.is_empty()
                    || p.len() > 63
                    || p.starts_with('-')
                    || p.ends_with('-')
                    || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
        let mut rule = Self {
            length: host.len() as u8,
            wildcard,
            ..Self::EMPTY
        };
        rule.bytes[..host.len()].copy_from_slice(host.as_bytes());
        Some(rule)
    }

    fn matches(&self, host: &str) -> bool {
        let suffix = &self.bytes[..usize::from(self.length)];
        if !self.wildcard {
            return suffix == host.as_bytes();
        }
        host.as_bytes()
            .strip_suffix(suffix)
            .is_some_and(|p| p.len() > 1 && p.ends_with(b"."))
    }
}

#[derive(Clone, Copy)]
pub struct AssetPolicy {
    hosts: [Host; 16],
    open_style: bool,
    sheets: links::Stylesheets,
    count: u8,
}

impl Default for AssetPolicy {
    fn default() -> Self {
        Self {
            hosts: [Host::EMPTY; 16],
            open_style: false,
            sheets: links::Stylesheets::default(),
            count: 0,
        }
    }
}

impl AssetPolicy {
    pub(crate) fn compile(header: &str) -> Self {
        let mut out = Self {
            open_style: links::unrestricted(header),
            ..Self::default()
        };
        for part in header.split(';') {
            let mut list = part.split_ascii_whitespace();
            let Some(name) = list.next() else {
                continue;
            };
            let style = name.eq_ignore_ascii_case("style-src");
            let script = name.eq_ignore_ascii_case("script-src");
            if name.eq_ignore_ascii_case("style-src-elem")
                || name.eq_ignore_ascii_case("script-src-elem")
            {
                return Self {
                    open_style: out.open_style,
                    ..Self::default()
                };
            }
            if !(style || script) {
                continue;
            }
            for token in list {
                let Some(mut item) = Host::new(token) else {
                    continue;
                };
                if let Some(existing) = out.hosts[..usize::from(out.count)]
                    .iter_mut()
                    .find(|h| h.bytes == item.bytes && h.wildcard == item.wildcard)
                {
                    existing.style |= style;
                    existing.script |= script;
                } else if let Some(slot) = out.hosts.get_mut(usize::from(out.count)) {
                    item.style = style;
                    item.script = script;
                    *slot = item;
                    out.count += 1;
                }
            }
        }
        out
    }

    fn matches(&self, url: &Url, kind: Kind) -> bool {
        self.hosts[..usize::from(self.count)].iter().any(|h| {
            h.matches(&url.host)
                && (kind == Kind::Script && h.script || kind == Kind::Style && h.style)
        })
    }

    pub(super) fn unprotected() -> Self {
        Self {
            open_style: true,
            ..Self::default()
        }
    }

    pub(super) fn bind(&mut self, host: &str, html: &str) {
        self.sheets = links::Stylesheets::collect(html, host, |name| {
            self.open_style
                || self.hosts[..usize::from(self.count)]
                    .iter()
                    .any(|h| h.style && h.matches(name))
        });
    }

    pub fn offered(&self, html: &str) -> bool {
        self.sheets.present()
            || self.count > 0
                && (html.contains("https://") || html.contains("https:\\/\\/"))
                && (html.contains(".css") || html.contains(".js"))
    }
}

pub struct Page<'a> {
    pub address: &'a str,
    pub scripts: bool,
    pub external: Option<(&'a AssetPolicy, &'a [u8])>,
}

impl Page<'_> {
    pub(crate) fn external_request(&self, message: &str) -> Option<(Kind, Url, String)> {
        let (policy, html) = self.external?;
        if message.len() > 512 {
            return None;
        }
        let (op, value) = message.split_once(' ')?;
        let kind = match op {
            "XCSS" if value.split('?').next()?.ends_with(".css") => Kind::Style,
            "XSCRIPT" if self.scripts && (value.ends_with(".js") || value.ends_with(".mjs")) => {
                Kind::Script
            }
            _ => return None,
        };
        let page = Url::parse(self.address)?;
        let url = Url::parse(value)?;
        if page.host == url.host || url.full() != value {
            return None;
        }
        if kind == Kind::Style && links::path(&url.path) && policy.sheets.matches(html, value) {
            return Some((kind, url, format!("https://{}", page.host)));
        }
        if !policy.matches(&url, kind) || !links::safe_path(&url.path) {
            return None;
        }
        let source = core::str::from_utf8(html).ok()?;

        if !(source.contains(&format!("\"{value}\""))
            || source.contains(&format!("'{value}'"))
            || kind == Kind::Script
                && source.contains(&format!("\"{}\"", value.replace('/', "\\/"))))
        {
            return None;
        }
        Some((kind, url, format!("https://{}", page.host)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ADDRESS: &str = "https://news.example.org/article?p=private";
    const HTML: &[u8] =
        br#"<link rel="stylesheet" href="https://a.cdn.example.org/css/base,common.css">
    <script type="application/json">{"src":"https:\/\/static.example.org\/main.js"}</script>"#;

    #[test]
    fn exact_source_match_and_explicit_hosts() {
        let policy = AssetPolicy::compile(
            "script-src https://static.example.org; style-src *.cdn.example.org",
        );
        let mut page = Page {
            address: ADDRESS,
            scripts: false,
            external: Some((&policy, HTML)),
        };
        let css = "XCSS https://a.cdn.example.org/css/base,common.css";
        let js = "XSCRIPT https://static.example.org/main.js";
        assert_eq!(
            page.external_request(css).unwrap().2,
            "https://news.example.org"
        );
        assert!(page.external_request(js).is_none());
        page.scripts = true;
        assert!(page.external_request(js).is_some());
        for cmd in [
            "XCSS https://a.cdn.example.org/css/other.css",
            "XCSS https://cdn.example.org/css/base.css",
            "XCSS https://a.cdn.example.org/css/base,common.css?x=1",
            "XCSS https://badcdn.example.org/css/base.css",
            "XSCRIPT https://a.cdn.example.org/css/base,common.css",
            "FETCH https://static.example.org/main.js",
            "XCSS https://a.cdn.example.org/foo/../css/base.css",
            "XCSS https://127.0.0.1/css/base.css",
        ] {
            assert!(page.external_request(cmd).is_none(), "{cmd}");
        }
        page.external = None;
        assert!(page.external_request(css).is_none());
        assert!(page.external_request(js).is_none());
    }

    #[test]
    fn no_broad_or_ambiguous_permissions() {
        for header in [
            "",
            "default-src *",
            "style-src https: 'self'",
            "style-src *.org",
            "style-src *.cdn.example.org/css",
            "style-src *.cdn.example.org; style-src-elem 'none'",
            "script-src https://a.cdn.example.org",
        ] {
            let policy = AssetPolicy::compile(header);
            let page = Page {
                address: ADDRESS,
                scripts: true,
                external: Some((&policy, HTML)),
            };
            assert!(page
                .external_request("XCSS https://a.cdn.example.org/css/base,common.css")
                .is_none());
        }
    }

    #[test]
    fn only_a_matching_static_stylesheet_can_use_a_permitted_origin() {
        let html = r#"<link rel='stylesheet' href='//static.example.org/v/main.css?v=1.2&amp;l=fr'>
        <link rel=stylesheet href="https://other.example.net/layout.css">
        <a href="https://cdn.example.net/not-a-sheet.css">other</a>"#;
        let command = "XCSS https://static.example.org/v/main.css?v=1.2&l=fr";
        for mut policy in [
            AssetPolicy::unprotected(),
            AssetPolicy::compile("default-src 'none'; style-src https:"),
            AssetPolicy::compile("img-src 'none'; script-src 'none'"),
            AssetPolicy::compile("style-src *.example.org"),
        ] {
            policy.bind("news.example.org", html);
            assert!(policy.offered(html));
            let page = Page {
                address: ADDRESS,
                scripts: true,
                external: Some((&policy, html.as_bytes())),
            };
            assert!(page.external_request(command).is_some());
            for other in [
                "XCSS https://cdn.example.net/not-a-sheet.css",
                "XCSS https://static.example.org/v/main.css?v=2.2&l=fr",
                "XCSS https://static.example.org/v/main.css?v=1.2",
                "XCSS https://static.example.org/v/main.css",
                "XSCRIPT https://static.example.org/v/main.js",
                "XIMAGE https://static.example.org/v/main.css?v=1.2&l=fr",
            ] {
                assert!(page.external_request(other).is_none(), "{other}");
            }
        }
        for policy in [
            "default-src 'self'",
            "default-src *; style-src 'self'",
            "style-src *; style-src-elem 'none'",
            "style-src https://other.example.net",
        ] {
            let mut answer = AssetPolicy::compile(policy);
            answer.bind("news.example.org", html);
            let page = Page {
                address: ADDRESS,
                scripts: true,
                external: Some((&answer, html.as_bytes())),
            };
            assert!(page.external_request(command).is_none(), "{policy}");
        }
    }

    #[test]
    fn linked_styles_never_turn_arbitrary_markup_into_network_permission() {
        for tag in [
            r#"<link rel=stylesheet href="https://cdn.example.net/theme.css?v=abc&fbclid=id">"#,
            r#"<link rel=stylesheet href="https://cdn.example.net/theme.css?query=a">"#,
            r#"<link rel=stylesheet href="https://cdn.example.net/theme.css?v=a&v=b">"#,
            r#"<link rel=stylesheet href="https://cdn.example.net/theme.css#id">"#,
            r#"<link rel=stylesheet href="https://cdn.example.net/../theme.css">"#,
            r#"<link rel=stylesheet href="https://cdn.example.net/theme.css" crossorigin="use-credentials">"#,
            r#"<link rel=stylesheet href="https://cdn.example.net/theme.css" href="https://other.example/theme.css">"#,
            r#"<link rel=preload href="https://cdn.example.net/theme.css">"#,
            r#"<script>"<link rel=stylesheet href='https://cdn.example.net/theme.css'>"</script>"#,
            r#"<template><link rel=stylesheet href="https://cdn.example.net/theme.css"></template>"#,
        ] {
            let mut policy = AssetPolicy::unprotected();
            policy.bind("news.example.org", tag);
            assert!(!policy.offered(tag), "{tag}");
        }
    }
}
