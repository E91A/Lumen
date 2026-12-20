mod catalog;
mod library;
mod links;
pub(super) use catalog::locale_list;
pub(super) use library::Library;

use crate::{address::Url, resource::Kind};
use alloc::{format, string::String};

#[derive(Clone, Copy)]
struct Host {
    bytes: [u8; 96],
    length: u8,
    wildcard: bool,
    style: bool,
    script: bool,
    picture: bool,
}

impl Host {
    const EMPTY: Self = Self {
        bytes: [0; 96],
        length: 0,
        wildcard: false,
        style: false,
        script: false,
        picture: false,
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
    open_picture: bool,
    linked: links::Links,
    libraries: library::Sources,
    count: u8,
}

impl Default for AssetPolicy {
    fn default() -> Self {
        Self {
            hosts: [Host::EMPTY; 16],
            open_style: false,
            open_picture: false,
            linked: links::Links::default(),
            libraries: library::Sources::default(),
            count: 0,
        }
    }
}

impl AssetPolicy {
    pub(crate) fn compile(header: &str) -> Self {
        let mut out = Self {
            open_style: links::unrestricted(header, Kind::Style),
            open_picture: links::unrestricted(header, Kind::Picture),
            ..Self::default()
        };
        let mut scripts = None;
        let mut override_script = false;
        for directive in header.split(';') {
            let Some(name) = directive.split_ascii_whitespace().next() else {
                continue;
            };
            if name.eq_ignore_ascii_case("script-src") {
                override_script |= scripts.is_some();
                scripts = Some(directive);
            }
            if name.eq_ignore_ascii_case("script-src-elem") {
                override_script = true;
            }
        }
        if !override_script {
            out.include(scripts, Kind::Script);
            out.libraries =
                library::Sources::from_directive(scripts, catalog::permits_https(header));
        }
        out.include(links::effective(header, Kind::Style), Kind::Style);
        out.include(links::effective(header, Kind::Picture), Kind::Picture);
        out
    }

    fn include(&mut self, source: Option<&str>, kind: Kind) {
        let Some(source) = source else {
            return;
        };
        for token in source.split_ascii_whitespace().skip(1) {
            let Some(item) = Host::new(token) else {
                continue;
            };
            let count = usize::from(self.count);
            let host = if let Some(index) = self.hosts[..count]
                .iter()
                .position(|h| h.bytes == item.bytes && h.wildcard == item.wildcard)
            {
                &mut self.hosts[index]
            } else if let Some(slot) = self.hosts.get_mut(count) {
                *slot = item;
                self.count += 1;
                slot
            } else {
                continue;
            };
            match kind {
                Kind::Style => host.style = true,
                Kind::Script => host.script = true,
                Kind::Picture => host.picture = true,
                _ => (),
            }
        }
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
            open_picture: true,
            ..Self::default()
        }
    }

    pub(super) fn bind(&mut self, host: &str, html: &str) {
        self.linked = links::Links::collect(html, host, |kind, name| {
            let picture = kind == Kind::Picture;
            let open = if picture {
                self.open_picture
            } else {
                self.open_style
            };
            open || self.hosts[..usize::from(self.count)]
                .iter()
                .any(|h| h.matches(name) && if picture { h.picture } else { h.style })
        });
    }

    pub(super) fn bind_libraries(&mut self, host: &str, covers: impl Fn(&str) -> bool) {
        if self.linked.images() {
            self.libraries.bind(host, covers);
        }
    }

    pub fn external_images(&self) -> bool {
        self.linked.images()
    }

    pub fn offered(&self, html: &str) -> bool {
        self.linked.present()
            || self.hosts[..usize::from(self.count)]
                .iter()
                .any(|h| h.script || h.style)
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
            "XIMAGE" => Kind::Picture,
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
        let linked = match kind {
            Kind::Picture => links::picture(&url.path),
            Kind::Style => links::sheet(&url.path),
            _ => false,
        };
        if linked && policy.linked.matches(html, kind, value) {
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

    #[test]
    fn only_a_sized_static_image_on_a_permitted_host_is_available() {
        let html = r#"<img width="200" height="128" src="//assets.example.org/picture.jpg">"#;
        let image = "XIMAGE https://assets.example.org/picture.jpg";
        for (csp, allowed) in [
            ("img-src *.example.org", true),
            ("default-src https:", true),
            ("default-src *.example.org", true),
            ("img-src 'none'", false),
            ("default-src 'self'", false),
            ("img-src https://other.example.org", false),
            ("default-src *; img-src 'self' data:", false),
        ] {
            let mut policy = AssetPolicy::compile(csp);
            policy.bind("news.example.org", html);
            assert_eq!(policy.external_images(), allowed);
            let page = Page {
                address: ADDRESS,
                scripts: false,
                external: Some((&policy, html.as_bytes())),
            };
            assert_eq!(page.external_request(image).is_some(), allowed, "{csp}");
            assert!(page
                .external_request("XIMAGE https://assets.example.org/other.jpg")
                .is_none());
            assert!(page
                .external_request("XIMAGE https://assets.example.org/picture.jpg?v=1")
                .is_none());
            assert!(page
                .external_request("FETCH https://assets.example.org/picture.jpg")
                .is_none());
        }
    }

    #[test]
    fn static_vector_icons_require_a_visible_size_and_the_exact_marked_up_source() {
        let html = r#"<button><span><div style="width: 20px; height: 20px;"><div><div><picture>
        <img src="https://cdn.example.net/icon.svg" alt="EN" style="object-fit: cover;">
        </picture></div></div></div></span></button>"#;
        let mut policy = AssetPolicy::compile("img-src https://cdn.example.net");
        policy.bind("news.example.org", html);
        assert!(policy.external_images());
        let page = Page {
            address: ADDRESS,
            scripts: true,
            external: Some((&policy, html.as_bytes())),
        };
        assert!(page
            .external_request("XIMAGE https://cdn.example.net/icon.svg")
            .is_some());
        for cmd in [
            "XIMAGE https://cdn.example.net/other.svg",
            "XIMAGE https://cdn.example.net/icon.svg?id=1",
            "FETCH https://cdn.example.net/icon.svg",
            "XSCRIPT https://cdn.example.net/icon.svg",
        ] {
            assert!(page.external_request(cmd).is_none());
        }
        for bad in [
            format!("<template>{html}</template>"),
            format!("<form>{html}</form>"),
            html.replace("20px", "1px"),
            html.replace("width: 20px", "width: 20px; width: 1px"),
            html.replace("20px", "20%"),
            html.replace("<div><picture>", "</div><div><picture>"),
            html.replace("<div><picture>", "<div><div><picture>"),
            html.replace("alt=\"EN\"", "alt=\"\""),
            html.replace("alt=", "width=1 alt="),
            html.replace("object-fit: cover", "display:none"),
            html.replace(".svg", ".jpg"),
            html.replace("cdn.example.net", "other.example.net"),
        ] {
            policy.bind("news.example.org", &bad);
            assert!(!policy.external_images(), "{bad}");
        }
    }

    #[test]
    fn excludes_small_credentialed_and_unlisted_remote_images() {
        for attrs in [
            "width=1 height=1",
            "width=99 height=1",
            "width=20 height=5",
            "width=200",
            "height=200",
            "width=64 height=64 crossorigin=use-credentials",
        ] {
            let html = format!("<img {attrs} src='https://cdn.example.net/ok.jpg'>");
            let mut policy = AssetPolicy::unprotected();
            policy.bind("news.example.org", &html);
            assert!(!policy.external_images(), "{attrs}");
        }
        for path in [
            "beacon.gif",
            "tiny.png?ref=test",
            "logo.svg#press",
            "other.js",
            "icons/../profile.jpg",
        ] {
            let html = format!("<img width=32 height=64 src='https://cdn.example.net/{path}'>");
            let mut policy = AssetPolicy::unprotected();
            policy.bind("news.example.org", &html);
            assert!(!policy.external_images(), "{path}");
        }
    }
}
