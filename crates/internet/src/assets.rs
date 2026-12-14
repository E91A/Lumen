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
    count: u8,
}

impl Default for AssetPolicy {
    fn default() -> Self {
        Self {
            hosts: [Host::EMPTY; 16],
            count: 0,
        }
    }
}

impl AssetPolicy {
    pub(crate) fn compile(header: &str) -> Self {
        let mut out = Self::default();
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
                return Self::default();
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

    pub fn offered(&self, html: &str) -> bool {
        self.count > 0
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
            "XCSS" if value.ends_with(".css") => Kind::Style,
            "XSCRIPT" if self.scripts && (value.ends_with(".js") || value.ends_with(".mjs")) => {
                Kind::Script
            }
            _ => return None,
        };
        let page = Url::parse(self.address)?;
        let url = Url::parse(value)?;
        if page.host == url.host
            || url.full() != value
            || !policy.matches(&url, kind)
            || !url.path.bytes().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, b'-' | b'/' | b'.' | b'_' | b'~' | b',')
            })
            || url.path.split('/').any(|s| s == "." || s == "..")
        {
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
}
