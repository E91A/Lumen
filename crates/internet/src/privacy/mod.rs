mod domains;
mod report;
pub use report::BlockReport;
use report::Rule;

use crate::{address::Url, resource::Kind, Result};
use alloc::string::String;

pub const BLOCKED: &str = "Tracking protection blocked this address.";
const PARAMETERS: &str = include_str!("../../../../assets/privacy/parameters.txt");
const ENDPOINTS: &str = include_str!("../../../../assets/privacy/endpoints.txt");

fn hex(byte: u8) -> Option<u8> {
    match byte.to_ascii_lowercase() {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte.to_ascii_lowercase() - b'a' + 10),
        _ => None,
    }
}

fn lower_ascii(text: &str, out: &mut [u8]) -> usize {
    let mut source = text.as_bytes();
    let mut n = 0;
    for dst in out {
        let Some((&ch, remainder)) = source.split_first() else {
            break;
        };
        source = remainder;
        let mut value = ch;
        if ch == b'%' && source.len() >= 2 {
            if let (Some(a), Some(b)) = (hex(source[0]), hex(source[1])) {
                value = (a << 4) | b;
                source = &source[2..];
            }
        }
        *dst = value.to_ascii_lowercase();
        n += 1;
    }
    n
}

fn campaign(field: &str) -> bool {
    let key = field.split_once('=').map_or(field, |(key, _)| key);
    if key.is_empty() || key.len() > 96 {
        return false;
    }
    let mut name = [0u8; 33];
    let length = lower_ascii(key, &mut name);
    PARAMETERS
        .lines()
        .any(|id| id.as_bytes() == &name[..length])
}

fn tracker_path(host: &str, path: &str) -> Option<&'static str> {
    let mut decoded = [0u8; crate::address::STYLE_URL];
    let count = lower_ascii(path, &mut decoded);
    let mut size = 0;
    for i in 0..=count {
        if i < count && decoded[i] != b'/' && decoded[i] != b'\\' {
            decoded[size] = decoded[i];
            size += 1;
        } else if size > 0 && decoded[size - 1] != b'/' {
            let begin = decoded[..size]
                .iter()
                .rposition(|&b| b == b'/')
                .map_or(0, |p| p + 1);
            match &decoded[begin..size] {
                b"." => size = begin,
                b".." => {
                    size = decoded[..begin.saturating_sub(1)]
                        .iter()
                        .rposition(|&b| b == b'/')
                        .map_or(0, |p| p + 1)
                }
                _ if i < count => {
                    decoded[size] = b'/';
                    size += 1;
                }
                _ => (),
            }
        }
    }
    let body = &decoded[..size];
    let route = body.strip_suffix(b"/").unwrap_or(body);
    let name = route.rsplit(|&c| c == b'/').next().unwrap_or_default();
    if let Some(rule) = ENDPOINTS.lines().find(|id| id.as_bytes() == name) {
        return Some(rule);
    }
    match route {
        b"cdn-cgi/rum" | b"cdn-cgi/rum.js" => Some("Cloudflare analytics"),
        b"gtag/js" => Some("Google tag"),
        b"g/collect" => Some("Google Analytics"),
        b"analytics/collect" | b"api/analytics/collect" => Some("Analytics endpoint"),
        b"api/telemetry" => Some("Telemetry endpoint"),
        b"tr" if host == "facebook.com" || host.ends_with(".facebook.com") => {
            Some("Facebook pixel")
        }
        _ => None,
    }
}

pub(super) fn guard_host(host: &str) -> Result<()> {
    if domains::blocked(host) {
        Err(BLOCKED)
    } else {
        Ok(())
    }
}

pub(super) fn guard(url: &mut Url, kind: Kind) -> Result<()> {
    screen(url, kind).map_err(|_| BLOCKED)
}

fn screen(url: &mut Url, kind: Kind) -> core::result::Result<(), Rule> {
    if let Some(domain) = domains::rule(&url.host) {
        return Err(Rule::named(domain));
    }
    let (path, query) = url.path.split_once('?').unwrap_or((&url.path, ""));
    if let Some(endpoint) = tracker_path(&url.host, path) {
        return Err(Rule::named(endpoint));
    }
    if query.is_empty() || !query.split('&').any(campaign) {
        return Ok(());
    }
    if kind != Kind::Document {
        return Err(Rule::named("Campaign identifier"));
    }
    let mut clean = String::with_capacity(url.path.len());
    clean.push_str(path);
    let mut separator = '?';
    for part in query
        .split('&')
        .filter(|field| !field.is_empty() && !campaign(field))
    {
        clean.push(separator);
        clean.push_str(part);
        separator = '&';
    }
    url.path = clean;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_functional_parameters_byte_for_byte() {
        let mut address=Url::parse("https://www.example.org/shop?utm_source=abc&q=Tea%26Cafe+Shop&sort=1&FBCLID=a&sort=2&data=utm_content%3D5&%67clid=n").unwrap();
        guard(&mut address, Kind::Document).unwrap();
        assert_eq!(
            address.path,
            "/shop?q=Tea%26Cafe+Shop&sort=1&sort=2&data=utm_content%3D5"
        );
        let mut bare = Url::parse("https://example.org/?utm_medium=x&msclkid=y").unwrap();
        guard(&mut bare, Kind::Document).unwrap();
        assert_eq!(bare.path, "/");
        let mut normal =
            Url::parse("https://example.org/?q=gtm.js&feed=1&utm_source_code=z&ref=a").unwrap();
        let original = normal.clone();
        guard(&mut normal, Kind::Document).unwrap();
        assert_eq!(normal, original);
    }

    #[test]
    fn prevents_known_beacons_on_otherwise_allowed_sites() {
        for value in [
            "https://example.org/metrics/Analytics.JS?id=abc",
            "https://example.org/abc/..//%67/collect?v=2",
            "https://example.org/a/%2e%2e/cdn-cgi/rum/",
            "https://example.org/api/telemetry",
            "https://example.org/path/track%69ng.gif",
            "https://www.facebook.com/tr/?id=123&ev=PageView",
            "https://connect.facebook.net/en_US/fbevents.js",
            "https://stats.google-analytics.com/collect",
            "https://sub.doubleclick.net/a",
        ] {
            let mut u = Url::parse(value).unwrap();
            for kind in [
                Kind::Document,
                Kind::Script,
                Kind::Style,
                Kind::Fetch,
                Kind::Picture,
            ] {
                assert_eq!(guard(&mut u, kind), Err(BLOCKED), "{value}");
            }
        }
        for value in [
            "https://example.org/tr/",
            "https://example.org/docs/analytics",
            "https://example.org/docs/analytics.js.html",
            "https://example.org/sprite.png?key=gtm.js",
            "https://www.facebook.com/",
            "https://static.xx.fbcdn.net/app.js",
        ] {
            let mut u = Url::parse(value).unwrap();
            assert!(guard(&mut u, Kind::Script).is_ok(), "{value}");
        }
    }

    #[test]
    fn never_rewrites_authenticated_assets() {
        let mut u = Url::parse("https://example.org/static/main.js?fbclid=a").unwrap();
        assert_eq!(guard(&mut u, Kind::Script), Err(BLOCKED));
        assert_eq!(u.path, "/static/main.js?fbclid=a");
    }
}
