use super::{Kind, Page, Url};
use alloc::{format, string::String};

const PREFIXES: [&str; 3] = ["assets", "static", "cdn"];
const CATALOGS: [&str; 7] = [
    "api", "catalog", "content", "data", "public", "services", "sls",
];

pub(super) fn build_time(stamp: &str, utc: u64) -> bool {
    if !matches!(stamp.len(), 10 | 13) || !stamp.bytes().all(|c| c.is_ascii_digit()) {
        return false;
    }
    stamp[..10]
        .parse::<u64>()
        .is_ok_and(|time| (1_420_070_400..=utc.saturating_add(86_400)).contains(&time))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sources {
    enabled: bool,
    covered: u8,
    catalogs: bool,
    services: u8,
}

impl Sources {
    pub fn from_directive(source: Option<&str>, catalogs: bool) -> Self {
        let mut enabled = false;
        for token in source.unwrap_or("").split_ascii_whitespace().skip(1) {
            match token {
                "https:" => enabled = true,
                "'self'" | "'unsafe-inline'" | "'unsafe-eval'" | "'report-sample'" => (),
                _ => return Self::default(),
            }
        }
        Self {
            enabled,
            catalogs,
            ..Self::default()
        }
    }

    pub fn bind(&mut self, host: &str, covers: impl Fn(&str) -> bool) {
        self.covered = 0;
        self.services = 0;
        if !self.enabled {
            return;
        }
        let site = host.strip_prefix("www.").unwrap_or(host);
        for (index, prefix) in PREFIXES.iter().enumerate() {
            if covers(&format!("{prefix}.{site}")) {
                self.covered |= 1 << index;
            }
        }
        if self.catalogs && self.covered != 0 {
            for (index, prefix) in CATALOGS.iter().enumerate() {
                if covers(&format!("{prefix}.{site}")) {
                    self.services |= 1 << index;
                }
            }
        }
    }

    fn allows_service(&self, host: &str, other: &str) -> bool {
        let Some((prefix, site)) = other.split_once('.') else {
            return false;
        };
        host != other
            && host.strip_prefix("www.").unwrap_or(host) == site
            && CATALOGS
                .iter()
                .enumerate()
                .any(|(i, name)| *name == prefix && self.services & (1 << i) != 0)
    }

    fn allows(&self, host: &str, other: &str) -> bool {
        let Some((prefix, site)) = other.split_once('.') else {
            return false;
        };
        host != other
            && host.strip_prefix("www.").unwrap_or(host) == site
            && PREFIXES
                .iter()
                .enumerate()
                .any(|(i, name)| *name == prefix && self.covered & (1 << i) != 0)
    }
}

#[derive(Default)]
pub(crate) struct Library {
    origin: String,
    host: String,
    directory: String,
}

impl Library {
    pub(crate) fn observe_image(
        &mut self,
        origin: &str,
        host: &str,
        policy: &super::AssetPolicy,
        covers: impl Fn(&str) -> bool,
    ) {
        if !self.host.is_empty() {
            return;
        }
        let Some(parent) = origin.strip_prefix("https://") else {
            return;
        };
        if policy.libraries.allows(parent, host) && covers(parent) {
            self.origin = origin.into();
            self.host = host.into();
        }
    }

    pub(crate) fn thumbnail(&self, page: &Page<'_>, value: &str) -> Option<(Kind, Url, String)> {
        if self.host.is_empty() || !page.scripts || value.len() > 256 {
            return None;
        }
        let (policy, html) = page.external?;
        let source = Url::parse(page.address)?;
        let url = Url::parse(value)?;
        if self.origin.strip_prefix("https://") != Some(source.host.as_str())
            || self.host != url.host
            || !policy.libraries.allows(&source.host, &url.host)
            || url.full() != value
            || !super::links::thumbnail_path(&url.path)
            || !policy.linked.thumbnail(html, value)
        {
            return None;
        }
        Some((Kind::Picture, url, self.origin.clone()))
    }

    pub(crate) fn catalog(
        &self,
        page: &Page<'_>,
        value: &str,
        utc: u64,
    ) -> Option<(Kind, Url, String)> {
        let sources = page.external?.0.libraries;
        if !sources.catalogs || self.host.is_empty() || !page.scripts || value.len() > 256 {
            return None;
        }
        let source = Url::parse(page.address)?;
        let url = Url::parse(value)?;
        let asset = self.host == url.host;
        if self.origin.strip_prefix("https://") != Some(source.host.as_str())
            || !sources.allows(&source.host, &self.host)
            || !asset && !sources.allows_service(&source.host, &url.host)
            || url.full() != value
            || !super::catalog::allowed(&url, asset, utc)
        {
            return None;
        }
        Some((Kind::Catalog, url, self.origin.clone()))
    }

    pub(crate) fn request(
        &mut self,
        page: &Page<'_>,
        value: &str,
        utc: u64,
    ) -> Option<(Kind, Url, String)> {
        if self.host.is_empty() || !page.scripts || value.len() > 480 {
            return None;
        }
        let (policy, _) = page.external?;
        let source = Url::parse(page.address)?;
        let url = Url::parse(value)?;
        if self.origin.strip_prefix("https://") != Some(source.host.as_str())
            || self.host != url.host
            || !policy.libraries.allows(&source.host, &url.host)
            || url.full() != value
        {
            return None;
        }
        let path = match url.path.split_once('?') {
            Some((path, query)) => {
                let stamp = query.strip_prefix("v=")?;
                if !build_time(stamp, utc) {
                    return None;
                }
                path
            }
            None => &url.path,
        };
        let (directory, file) = path.rsplit_once('/')?;
        let basename = file
            .strip_suffix(".js")
            .or_else(|| file.strip_suffix(".mjs"))?;
        if self.directory.is_empty() {
            let (root, package) = directory.strip_prefix('/')?.split_once('/')?;
            if !matches!(root, "lib" | "assets" | "dist" | "static")
                || !identifier(package, 64)
                || !matches!(basename, "remoteEntry" | "main" | "index")
            {
                return None;
            }
            self.directory = directory.into();
        } else {
            if directory.strip_suffix("/assets") != Some(self.directory.as_str())
                && directory != self.directory
            {
                return None;
            }
            let offset = basename
                .get(..basename.len().checked_sub(6)?)?
                .rfind(['-', '.'])?;
            let label = &basename[..offset];
            let version = &basename[offset + 1..];
            if !identifier(label, 150)
                || !(6..=32).contains(&version.len())
                || !identifier(version, 32)
            {
                return None;
            }
        }
        Some((Kind::Script, url, self.origin.clone()))
    }
}

fn identifier(value: &str, limit: usize) -> bool {
    (1..=limit).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AssetPolicy;

    const ORIGIN: &str = "https://www.example.org";
    const ASSET: &str = "assets.example.org";
    const ENTRY: &str = "https://assets.example.org/lib/ui/remoteEntry.js?v=1760140173000";
    const NOW: u64 = 1_800_000_000;

    fn page(policy: &AssetPolicy) -> Page<'_> {
        Page {
            address: ORIGIN,
            scripts: true,
            external: Some((policy, b"")),
        }
    }

    #[test]
    fn catalogs_require_a_verified_sibling_and_allow_only_the_granted_asset_service() {
        let api = "https://api.example.org/v2/categories?lang=en";
        let translations = "https://assets.example.org/locales/fr.json";
        let mut policy = AssetPolicy::compile("default-src https:; script-src https:");
        policy.libraries.bind("www.example.org", |name| {
            name == ASSET || name == "api.example.org"
        });
        let mut grant = Library::default();
        assert!(grant.catalog(&page(&policy), api, NOW).is_none());
        grant.observe_image(ORIGIN, ASSET, &policy, |_| true);
        for url in [translations, api] {
            assert_eq!(
                grant.catalog(&page(&policy), url, NOW).unwrap().0,
                Kind::Catalog
            );
            let mut off = page(&policy);
            off.scripts = false;
            assert!(grant.catalog(&off, url, NOW).is_none());
            off.scripts = true;
            off.external = None;
            assert!(grant.catalog(&off, url, NOW).is_none());
        }
        for address in [
            "https://api.example.net/v2/categories",
            "https://catalog.example.org/v2/categories",
            "https://cdn.example.org/locales/fr.json",
            "https://api.example.org/v2/categories#private",
            "https://api.example.org/v2/../v2/categories",
        ] {
            assert!(grant.catalog(&page(&policy), address, NOW).is_none());
        }
        let off = AssetPolicy::compile("script-src https:; connect-src 'self'");
        assert!(grant.catalog(&page(&off), api, NOW).is_none());
    }

    #[test]
    fn thumbnails_require_the_original_picture_and_a_previously_verified_sibling() {
        let html = r#"<img width=32 height=32 src="https://assets.example.org/logo.svg">
            <div class="tile"><picture>
            <img src="https://assets.example.org/img/catalog/tile.webp" alt="" decoding="async" style="object-fit: cover;">
            </picture></div>"#;
        let asset = "https://assets.example.org/img/catalog/tile.webp";
        let mut policy = AssetPolicy::compile("script-src https:; img-src https:");
        policy.bind("www.example.org", html);
        policy.bind_libraries("www.example.org", |host| host == ASSET);
        let mut grant = Library::default();
        let mut original = Page {
            address: ORIGIN,
            scripts: true,
            external: Some((&policy, html.as_bytes())),
        };
        assert!(grant.thumbnail(&original, asset).is_none());
        assert!(original
            .external_request(&format!("XIMAGE {asset}"))
            .is_none());
        grant.observe_image(ORIGIN, ASSET, &policy, |name| name == "www.example.org");
        assert_eq!(grant.thumbnail(&original, asset).unwrap().0, Kind::Picture);
        assert!(grant
            .thumbnail(&original, &asset.replace("tile.webp", "private.png"))
            .is_none());
        assert!(grant
            .thumbnail(&original, &format!("{asset}?session=1"))
            .is_none());
        original.address = "https://other.example.org";
        assert!(grant.thumbnail(&original, asset).is_none());
        original.address = ORIGIN;
        original.scripts = false;
        assert!(grant.thumbnail(&original, asset).is_none());
        original.scripts = true;
        original.external = None;
        assert!(grant.thumbnail(&original, asset).is_none());
        for sample in [
            html.replace("<picture>", "<div>"),
            html.replace("alt=\"\"", "width=\"1\" alt=\"\""),
            html.replace("decoding=", "crossorigin=\"use-credentials\" decoding="),
            html.replace("object-fit: cover", "display:none"),
            html.replace("<picture>", "<template><picture>"),
            html.replace("<picture>", "<form><picture>"),
            html.replace("/img/", "/private/"),
            html.replace("/img/", "/img/../private/"),
            html.replace("tile.webp", "tile.svg"),
            html.replace("tile.webp", "tile.webp?id=4"),
            html.replace("assets.example.org", "assets.other.org"),
        ] {
            let mut denied = policy;
            denied.bind("www.example.org", &sample);
            let page = Page {
                address: ORIGIN,
                scripts: true,
                external: Some((&denied, sample.as_bytes())),
            };
            let value = sample
                .split("src=\"")
                .nth(2)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            assert!(grant.thumbnail(&page, value).is_none(), "{sample}");
        }
        let mut restricted = AssetPolicy::compile("script-src https:; img-src 'self'");
        restricted.bind("www.example.org", html);
        assert!(!restricted.linked.thumbnail(html.as_bytes(), asset));
    }

    #[test]
    fn only_a_named_sibling_with_matching_certificates_and_policy_can_supply_a_library() {
        for (directive, expected) in [
            ("", false),
            ("default-src https:", false),
            ("script-src *", false),
            ("script-src 'none'; script-src https:", false),
            ("script-src https:; SCRIPT-src https:", false),
            ("script-src 'self'", false),
            ("script-src 'strict-dynamic' https:", false),
            ("script-src https:; script-src-elem 'none'", false),
            ("script-src https: 'nonce-random'", false),
            ("script-src https: 'unsafe-inline'", true),
        ] {
            let mut policy = AssetPolicy::compile(directive);
            let mut grant = Library::default();
            grant.observe_image(ORIGIN, ASSET, &policy, |_| true);
            assert!(grant.request(&page(&policy), ENTRY, NOW).is_none());
            policy
                .libraries
                .bind("www.example.org", |name| name == ASSET);
            for host in [
                "other.example.org",
                "assets.other.org",
                "assets.example.org.invalid",
                "cdn.example.org",
            ] {
                grant.observe_image(ORIGIN, host, &policy, |_| true);
                assert!(grant.host.is_empty());
            }
            grant.observe_image(ORIGIN, ASSET, &policy, |_| false);
            assert!(grant.host.is_empty());
            grant.observe_image(ORIGIN, ASSET, &policy, |h| h == "www.example.org");
            assert_eq!(
                grant.request(&page(&policy), ENTRY, NOW).is_some(),
                expected
            );
        }
    }

    #[test]
    fn one_package_fixed_paths_and_build_dates_only() {
        let mut policy = AssetPolicy::compile("script-src https:");
        policy.libraries.bind("www.example.org", |_| true);
        let mut grant = Library::default();
        grant.observe_image(ORIGIN, ASSET, &policy, |_| true);
        for bad in [
            "https://assets.example.org/lib/ui/api.js",
            "https://assets.example.org/lib/ui/index.js?v=2000000000",
            "https://assets.example.org/lib/ui/index.js?v=12345",
            "https://assets.example.org/lib/ui/../main.js",
            "https://assets.example.org/lib/./main.js",
            "https://assets.example.org/lib/ui/index.js?ref=1760140173",
            "https://assets.example.org/lib/ui/main.js#frag",
            "http://assets.example.org/lib/ui/index.js",
            "https://cdn.example.org/lib/ui/index.js",
        ] {
            assert!(grant.request(&page(&policy), bad, NOW).is_none(), "{bad}");
        }
        let mut test = page(&policy);
        test.scripts = false;
        assert!(grant.request(&test, ENTRY, NOW).is_none());
        test.scripts = true;
        test.external = None;
        assert!(grant.request(&test, ENTRY, NOW).is_none());
        let main = grant.request(&page(&policy), ENTRY, NOW).unwrap();
        assert_eq!(main.0, Kind::Script);
        assert_eq!(main.2, ORIGIN);
        for file in [
            "assets/dialog-aB1C2def.js",
            "assets/helper-abC1-dEF.js",
            "vendor.12345678.mjs?v=1760140173",
        ] {
            let url = format!("https://assets.example.org/lib/ui/{file}");
            assert!(grant.request(&page(&policy), &url, NOW).is_some());
        }
        for file in [
            "../other/main.js",
            "assets/../bad-abcdef.js",
            "assets/analytics.js",
            "assets/a-abcdef.js?t=1",
            "subdir/load-1234567.js",
            "assets/a-abc.js",
            "assets/a-abc123.js?v=1760140173&x=secret",
            "x%2Fy-12345678.js",
        ] {
            let url = format!("https://assets.example.org/lib/ui/{file}");
            assert!(grant.request(&page(&policy), &url, NOW).is_none());
        }
    }
}
