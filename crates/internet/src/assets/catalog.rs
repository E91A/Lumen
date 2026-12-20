use super::library::build_time;
use super::Url;

fn locale(tag: &str) -> bool {
    let (language, region) = match tag.split_once(['-', '_']) {
        Some((language, region)) => (language, Some(region)),
        None => (tag, None),
    };
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && region.is_none_or(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_alphabetic()))
}

fn version(value: &str) -> bool {
    let digits = value.strip_prefix('v').unwrap_or(value);
    (1..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

fn directory(path: &str) -> bool {
    let Some(parts) = path.strip_prefix('/') else {
        return false;
    };
    let mut count = 0;
    for part in parts.split('/') {
        count += 1;
        if count > 4
            || !(matches!(
                part,
                "api"
                    | "public"
                    | "shop"
                    | "catalog"
                    | "store"
                    | "offer"
                    | "offers"
                    | "product"
                    | "products"
                    | "content"
                    | "navigation"
                    | "directory"
            ) || part.starts_with('v') && version(part))
        {
            return false;
        }
    }
    true
}

fn public_query(query: Option<&str>) -> bool {
    let Some(query) = query else {
        return true;
    };
    let mut used = 0;
    for field in query.split('&') {
        let Some((key, value)) = field.split_once('=') else {
            return false;
        };
        let bit = match key {
            "language" | "lang" | "locale" if locale(value) => 1,
            "version" | "v" | "tree_version" if version(value) => 2,
            _ => return false,
        };
        if used & bit != 0 {
            return false;
        }
        used |= bit;
    }
    true
}

fn translation(directory: &str, file: &str) -> bool {
    let Some(language) = file.strip_suffix(".json") else {
        return false;
    };
    let Some(parts) = directory.strip_prefix('/') else {
        return false;
    };
    let mut count = 0;
    let mut named = false;
    for part in parts.split('/') {
        count += 1;
        if count > 4
            || part.is_empty()
            || part.len() > 24
            || !part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit())
        {
            return false;
        }
        named |= matches!(
            part,
            "translations" | "locale" | "locales" | "i18n" | "lang"
        );
    }
    named && locale(language)
}

pub(crate) fn locale_list(path: &str) -> bool {
    let Some((folder, file)) = path.rsplit_once('/') else {
        return false;
    };
    matches!(folder, "/locale" | "/locales")
        && matches!(
            file.strip_suffix(".json").unwrap_or(file),
            "country" | "countries" | "language" | "languages" | "currency" | "currencies"
        )
}

pub(super) fn allowed(url: &Url, static_host: bool, utc: u64) -> bool {
    let (path, query) = url
        .path
        .split_once('?')
        .map_or((url.path.as_str(), None), |(path, query)| {
            (path, Some(query))
        });
    let Some((folder, file)) = path.rsplit_once('/') else {
        return false;
    };
    if static_host {
        translation(folder, file)
            && query
                .is_none_or(|value| value.strip_prefix("v=").is_some_and(|v| build_time(v, utc)))
    } else if locale_list(path) {
        matches!(
            query,
            None | Some("include_inactive=0" | "include_inactive=1")
        )
    } else {
        let name = file.strip_suffix(".json").unwrap_or(file);
        matches!(
            name,
            "category" | "categories" | "menu" | "navigation" | "taxonomy"
        ) && directory(folder)
            && public_query(query)
    }
}

pub(super) fn permits_https(header: &str) -> bool {
    let mut default = None;
    let mut connect = None;
    for part in header.split(';') {
        let mut tokens = part.split_ascii_whitespace();
        let Some(name) = tokens.next() else {
            continue;
        };
        let directive = if name.eq_ignore_ascii_case("connect-src") {
            &mut connect
        } else if name.eq_ignore_ascii_case("default-src") {
            &mut default
        } else {
            continue;
        };
        if directive.replace(tokens.any(|v| v == "https:")).is_some() {
            return false;
        }
    }
    connect.or(default) == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_sources_require_explicit_permission() {
        for (source, expected) in [
            ("", false),
            ("default-src https:", true),
            ("default-src https:; connect-src 'self'", false),
            ("default-src https:; connect-src *", false),
            ("default-src 'none'; connect-src https:", true),
            ("connect-src 'none'; connect-src https:", false),
        ] {
            assert_eq!(permits_https(source), expected);
        }
    }

    #[test]
    fn translations_and_directories_reject_profile_and_tracking_fields() {
        let check = |path: &str, asset| {
            let url = Url::parse(&alloc::format!("https://api.example.org{path}")).unwrap();
            allowed(&url, asset, 1_800_000_000)
        };
        for path in [
            "/i18n/fr-FR.json",
            "/translations/web/en.json?v=1780821234000",
        ] {
            assert!(check(path, true));
            assert!(!check(path, false));
        }
        for path in [
            "/api/categories",
            "/v2/offer/category?tree_version=12&language=fr",
            "/public/menu.json?lang=en",
            "/locale/country?include_inactive=0",
            "/locales/languages.json",
            "/locale/currencies?include_inactive=1",
        ] {
            assert!(check(path, false));
            assert!(!check(path, true));
        }
        for path in [
            "/account/categories",
            "/v3/orders",
            "/api/categories?language=en&lang=fr",
            "/api/categories?language=fr&uid=43",
            "/v2/category?tree_version=8888",
            "/api/categories?ref=tracker",
            "/api/category?lang=en%26uid",
            "/api/track",
            "/api//categories",
            "/locale/profile.json",
            "/locale/country?include_inactive=2",
            "/locale/countries?uid=9",
            "/locale/currency?include_inactive=1&uid=43",
            "/locales/language?track=abc",
            "/account/locale/country",
            "/config/en.json",
            "/i18n/en.json?v=9999999999",
            "/lang/fr.json?v=1780821234000&id=4",
        ] {
            assert!(!check(path, true), "{path}");
            assert!(!check(path, false), "{path}");
        }
    }
}
