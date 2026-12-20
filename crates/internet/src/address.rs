use alloc::{
    format,
    string::{String, ToString},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub host: String,
    pub path: String,
}
pub const MAX_URL: usize = 480;
pub(super) const STYLE_URL: usize = 1536;

impl Url {
    pub fn parse(raw: &str) -> Option<Self> {
        Self::bounded(raw, MAX_URL)
    }

    pub(super) fn stylesheet(raw: &str) -> Option<Self> {
        Self::bounded(raw, STYLE_URL)
    }

    fn bounded(raw: &str, limit: usize) -> Option<Self> {
        if raw.len() > limit
            || !raw
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'<' | b'>' | b'"'))
        {
            return None;
        }
        let path = raw.strip_prefix("https://")?.split('#').next()?;
        let delim = path.find(['/', '?']).unwrap_or(path.len());
        let (authority, value) = path.split_at(delim);
        let host = authority
            .strip_suffix(":443")
            .unwrap_or(authority)
            .to_ascii_lowercase();
        if host.len() > 253 || !host.contains('.') {
            return None;
        }
        for label in host.split('.') {
            if label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || label.starts_with("xn--")
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return None;
            }
        }
        let tld = host.rsplit('.').next()?;
        if tld.len() < 2
            || !tld.bytes().all(|c| c.is_ascii_alphabetic())
            || matches!(
                tld,
                "home"
                    | "localhost"
                    | "local"
                    | "test"
                    | "lan"
                    | "corp"
                    | "internal"
                    | "arpa"
                    | "onion"
                    | "invalid"
            )
        {
            return None;
        }
        if value.starts_with("//") {
            return None;
        }
        let path = if value.starts_with('/') {
            value.to_string()
        } else {
            format!("/{value}")
        };
        if 8 + host.len() + path.len() > limit {
            return None;
        }
        Some(Self { host, path })
    }

    pub fn full(&self) -> String {
        format!("https://{}{}", self.host, self.path)
    }

    pub fn link(&self, href: &str) -> Option<Self> {
        if href.starts_with("//") && href.len() <= MAX_URL - 6 {
            return Self::parse(&format!("https:{href}"));
        }
        self.join(href)
    }

    pub(super) fn document_redirect(&self, location: &str) -> Option<Self> {
        if location.len() > MAX_URL {
            return None;
        }
        if let Some(target) = location.strip_prefix("http://") {
            let upgraded = Self::parse(&format!("https://{target}"))?;
            if upgraded.host.strip_prefix("www.") == Some(&self.host)
                || self.host.strip_prefix("www.") == Some(&upgraded.host)
            {
                return Some(upgraded);
            }
            return None;
        }
        self.link(location)
    }

    pub fn join(&self, href: &str) -> Option<Self> {
        if href.is_empty() || href.len() > MAX_URL || href.starts_with('#') {
            return None;
        }
        if href.starts_with("https://") {
            return Self::parse(href);
        }
        if href.starts_with("//") || href.split('/').next()?.contains(':') {
            return None;
        }
        let original = self.path.split('?').next()?;
        let path = if href.starts_with('/') {
            href.to_string()
        } else if href.starts_with('?') {
            format!("{original}{href}")
        } else {
            format!("{}/{href}", original.rsplit_once('/')?.0)
        };
        Self::parse(&format!("https://{}{path}", self.host))
    }
}

pub fn public_ip(ip: [u8; 4]) -> bool {
    !matches!(
        ip,
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_locations_never_admit_other_protocols_or_credentials() {
        let url = Url::parse("https://WWW.IANA.ORG:443/about/info#end").unwrap();
        assert_eq!(url.full(), "https://www.iana.org/about/info");
        assert_eq!(
            url.join("more").unwrap().full(),
            "https://www.iana.org/about/more"
        );
        assert_eq!(
            url.join("/page").unwrap().full(),
            "https://www.iana.org/page"
        );
        for bad in [
            "http://www.iana.org/",
            "file:///notes",
            "https://localhost",
            "https://printer.local/",
            "https://127.0.0.1/",
            "https://user@a.example",
            "https://www.iana.org:8443",
            "https://a.org//bad",
            "https://a.org/\r\n",
            "https://xn--bad.org",
            "https://www.iana.org\\@test.net/",
        ] {
            assert!(Url::parse(bad).is_none());
        }
        for bad in [
            "javascript:alert(1)",
            "//wrong.site/path",
            "file:///file",
            "data:x",
            "mailto:a@b.c",
        ] {
            assert!(url.join(bad).is_none());
        }
    }

    #[test]
    fn document_links_can_inherit_https() {
        let base = Url::parse("https://www.iana.org/").unwrap();
        assert_eq!(
            base.link("//example.org/test").unwrap().full(),
            "https://example.org/test"
        );
        assert!(base.join("//example.org/test").is_none());
        for bad in [
            "///foo.org",
            "//user:pass@example.org",
            "//127.0.0.1/",
            "//router.local/",
            "//evil.org:8888/",
            "//example.org\\@foo.org/",
        ] {
            assert!(base.link(bad).is_none());
        }
    }

    #[test]
    fn alias_redirects_remain_https_and_subject_to_normal_url_limits() {
        let host = Url::parse("https://example.org/").unwrap();
        let www = host
            .document_redirect("http://www.example.org/store?x=3")
            .unwrap();
        assert_eq!(www.full(), "https://www.example.org/store?x=3");
        assert_eq!(
            www.document_redirect("http://example.org/"),
            Some(host.clone())
        );
        for invalid in [
            "http://example.org/",
            "http://www.example.org:80/",
            "http://www.example.org.evil.com/",
            "http://www.example.org@evil.com/",
            "http://other.example.org/",
            "http://127.0.0.1/",
            "//home.local/",
            "javascript:alert(1)",
        ] {
            assert!(host.document_redirect(invalid).is_none());
        }
    }

    #[test]
    fn rejects_internal_peers() {
        for value in [
            [10, 0, 2, 2],
            [127, 0, 0, 1],
            [0, 1, 2, 3],
            [172, 16, 2, 7],
            [169, 254, 169, 254],
            [192, 168, 0, 1],
            [100, 100, 100, 100],
            [224, 0, 0, 251],
            [255, 255, 255, 255],
        ] {
            assert!(!public_ip(value));
        }
        assert!(public_ip([93, 184, 216, 34]));
    }
}
