const MODULES: u8 = 96;
pub(super) const MODULE_SIZE: usize = 512 * 1024;
const MODULE_BYTES: usize = 1792 * 1024;
const LIBRARY_MODULES: u8 = 12;
const LIBRARY_BYTES: usize = 384 * 1024;
const CATALOG_BYTES: usize = 256 * 1024;
const SMALL_ASSETS: u8 = 12;
const THUMBNAILS: u8 = 6;
const SMALL_BYTES: usize = 128 * 1024;

const SMALL_FILE: usize = 32 * 1024;
const LIBRARY_FILE: usize = 192 * 1024;
const CATALOG_FILE: usize = 160 * 1024;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum RequestClass {
    #[default]
    Ordinary,
    Stylesheet,
    Module,
    Library,
    Catalog,
    Icon,
    Thumbnail,
    ComponentStyle,
}

impl RequestClass {
    pub(super) fn parse(message: &str) -> Option<(Self, &str)> {
        let (action, address) = message.split_once(' ')?;
        let class = match action {
            "CSS" => Self::Stylesheet,
            "MODULE" => Self::Module,
            "XMODULE" => Self::Library,
            "XCATALOG" => Self::Catalog,
            "XTHUMB" => Self::Thumbnail,
            "ICON" => Self::Icon,
            "STYLE" => Self::ComponentStyle,
            "IMAGE" | "XIMAGE" | "XCSS" | "SCRIPT" | "XSCRIPT" | "FETCH" => Self::Ordinary,
            _ => return None,
        };
        Some((class, address))
    }

    pub fn parallel(self) -> bool {
        matches!(self, Self::Stylesheet | Self::Module)
    }

    pub(super) fn sibling(self) -> bool {
        matches!(self, Self::Catalog | Self::Library | Self::Thumbnail)
    }

    pub(super) fn file_limit(self) -> Option<usize> {
        match self {
            Self::Ordinary | Self::Stylesheet => None,
            Self::Module => Some(MODULE_SIZE),
            Self::Library => Some(LIBRARY_FILE),
            Self::Catalog => Some(CATALOG_FILE),
            Self::ComponentStyle | Self::Icon | Self::Thumbnail => Some(SMALL_FILE),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct ResourceBudget {
    attempts: u8,
    requests: u8,
    modules: u8,
    bytes: usize,
    activated: bool,
    library: u8,
    library_bytes: usize,
    catalogs: u8,
    catalog_bytes: usize,
    small: u8,
    thumbnails: u8,
    small_bytes: usize,
}

impl ResourceBudget {
    pub fn activate(&mut self) {
        self.activated = true;
    }

    pub fn attempt(&mut self, message: &str, scripts: bool) -> Option<RequestClass> {
        let (class, address) = RequestClass::parse(message)?;
        let fixed = || address.starts_with("https://") && !address.contains(['?', '#', '%']);
        match class {
            RequestClass::Module => {
                if !scripts
                    || self.modules >= MODULES
                    || self.bytes >= MODULE_BYTES
                    || !fixed()
                    || !address.ends_with(".js") && !address.ends_with(".mjs")
                {
                    return None;
                }
                self.modules += 1;
            }
            RequestClass::Catalog => {
                let allowed = if self.activated { 4 } else { 2 };
                if !scripts
                    || self.modules == 0
                    || self.catalogs >= allowed
                    || self.catalog_bytes >= CATALOG_BYTES
                {
                    return None;
                }
                if !self.activated {
                    let url = crate::address::Url::parse(address)?;
                    if crate::assets::locale_list(url.path.split('?').next()?) {
                        return None;
                    }
                }
                self.catalogs += 1;
            }
            RequestClass::Library => {
                if !self.activated
                    || !scripts
                    || self.modules == 0
                    || self.modules >= MODULES
                    || self.library >= LIBRARY_MODULES
                    || self.library_bytes >= LIBRARY_BYTES
                {
                    return None;
                }
                self.modules += 1;
                self.library += 1;
            }
            RequestClass::Thumbnail => {
                if !scripts
                    || self.thumbnails >= THUMBNAILS
                    || self.small_bytes >= SMALL_BYTES
                    || !fixed()
                    || address.len() > 256
                {
                    return None;
                }
                self.thumbnails += 1;
            }
            RequestClass::Icon | RequestClass::ComponentStyle => {
                let valid = if class == RequestClass::Icon {
                    address.ends_with(".svg")
                } else {
                    scripts && self.modules > 0 && address.ends_with(".css")
                };
                if self.small >= SMALL_ASSETS
                    || self.small_bytes >= SMALL_BYTES
                    || !fixed()
                    || !valid
                {
                    return None;
                }
                self.small += 1;
            }
            RequestClass::Ordinary | RequestClass::Stylesheet => {
                if self.attempts >= 48 || self.requests >= 24 {
                    return None;
                }
                self.attempts += 1;
            }
        }
        Some(class)
    }

    pub fn sent(&mut self, class: RequestClass) {
        if matches!(class, RequestClass::Ordinary | RequestClass::Stylesheet) {
            self.requests = self.requests.saturating_add(1);
        }
    }

    fn charge_small(&mut self, size: usize) -> bool {
        let valid = (1..=SMALL_FILE).contains(&size) && size <= SMALL_BYTES - self.small_bytes;
        self.small_bytes = (self.small_bytes + size.min(SMALL_BYTES)).min(SMALL_BYTES);
        valid
    }

    pub fn receive_icon(&mut self, kind: &str, mime: &str, size: usize) -> bool {
        self.charge_small(size) && kind == "BINARY" && mime == "image/svg+xml"
    }

    pub fn receive_thumbnail(&mut self, kind: &str, mime: &str, size: usize) -> bool {
        self.charge_small(size)
            && kind == "BINARY"
            && matches!(mime, "image/png" | "image/jpeg" | "image/webp")
    }

    pub fn receive_style(&mut self, kind: &str, body: &str, payload: &[u8]) -> bool {
        source_size("SHEET", kind, body, payload).is_some_and(|size| self.charge_small(size))
    }

    pub fn receive_catalog(&mut self, kind: &str, body: &str, payload: &[u8]) -> bool {
        if kind != "RESOURCE" || !payload.is_empty() {
            return false;
        }
        let length = body.len();
        let valid =
            (1..=CATALOG_FILE).contains(&length) && length <= CATALOG_BYTES - self.catalog_bytes;
        self.catalog_bytes = self.catalog_bytes.saturating_add(length).min(CATALOG_BYTES);
        valid
    }

    pub fn receive_library(&mut self, kind: &str, body: &str, payload: &[u8]) -> bool {
        let Some(length) = source_size("SCRIPT", kind, body, payload) else {
            return false;
        };
        let valid =
            (1..=LIBRARY_FILE).contains(&length) && length <= LIBRARY_BYTES - self.library_bytes;
        self.library_bytes = (self.library_bytes + length.min(LIBRARY_BYTES)).min(LIBRARY_BYTES);
        valid
    }

    pub fn receive_module(&mut self, kind: &str, body: &str, payload: &[u8]) -> bool {
        let Some(length) = source_size("SCRIPT", kind, body, payload) else {
            return false;
        };
        let valid = length <= MODULE_SIZE && length <= MODULE_BYTES - self.bytes;
        self.bytes = (self.bytes + length.min(MODULE_BYTES)).min(MODULE_BYTES);
        valid
    }
}

fn source_size(packed: &str, kind: &str, body: &str, payload: &[u8]) -> Option<usize> {
    match kind {
        "RESOURCE" if payload.is_empty() => Some(body.len()),
        _ if kind == packed && payload.len() >= 18 && body.is_empty() => {
            let mut footer = [0; 4];
            footer.copy_from_slice(&payload[payload.len() - 4..]);
            Some(u32::from_le_bytes(footer) as usize)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_data_cannot_consume_the_module_or_picture_budget() {
        let api = "XCATALOG https://api.example.org/v2/categories";
        let mut budget = ResourceBudget::default();
        assert_eq!(budget.attempt(api, true), None);
        budget
            .attempt("MODULE https://example.org/main.js", true)
            .unwrap();
        let regions = "XCATALOG https://api.example.org/locale/countries?include_inactive=0";
        assert_eq!(budget.attempt(regions, true), None);
        assert_eq!(budget.attempt(api, false), None);
        assert_eq!(budget.attempt(api, true), Some(RequestClass::Catalog));
        assert_eq!(budget.attempt(api, true), Some(RequestClass::Catalog));
        assert_eq!(budget.attempt(api, true), None);
        budget.activate();
        assert_eq!(budget.attempt(regions, true), Some(RequestClass::Catalog));
        assert_eq!(budget.attempt(api, true), Some(RequestClass::Catalog));
        budget.activate();
        assert_eq!(budget.attempt(api, true), None);
        assert!(!budget.receive_catalog("SCRIPT", "", &[1]));
        assert!(budget.receive_catalog("RESOURCE", &"x".repeat(160 * 1024), &[]));
        assert!(!budget.receive_catalog("RESOURCE", &"x".repeat(96 * 1024 + 1), &[]));
        assert_eq!(
            budget.attempt("FETCH https://example.org/data", true),
            Some(RequestClass::Ordinary)
        );
    }

    const MODULE: &str = "MODULE https://example.org/static/main.js";

    #[test]
    fn denied_requests_count_against_attempts_but_do_not_reserve_an_image_slot() {
        let mut budget = ResourceBudget::default();
        for _ in 0..24 {
            assert_eq!(
                budget.attempt("IMAGE a", false),
                Some(RequestClass::Ordinary)
            );
        }
        for _ in 0..24 {
            let class = budget.attempt("CSS b", false).unwrap();
            assert_eq!(class, RequestClass::Stylesheet);
            budget.sent(class);
        }
        assert!(budget.attempt("CSS c", true).is_none());
        assert!(budget.attempt(MODULE, true).is_some());
        let mut full = ResourceBudget::default();
        for _ in 0..24 {
            let class = full.attempt("IMAGE a", false).unwrap();
            full.sent(class);
        }
        assert!(full.attempt("SCRIPT c", true).is_none());
    }

    #[test]
    fn library_modules_require_interaction_and_a_first_party_graph() {
        let request = "XMODULE https://assets.example.org/lib/controls/main.js";
        let mut budget = ResourceBudget::default();
        budget.activate();
        assert!(budget.attempt(request, true).is_none());
        let mut budget = ResourceBudget::default();
        assert_eq!(budget.attempt(MODULE, true), Some(RequestClass::Module));
        assert!(budget.attempt(request, true).is_none());
        budget.activate();
        assert!(budget.attempt(request, false).is_none());
        let mut limited = budget;
        for _ in 0..LIBRARY_MODULES {
            assert_eq!(limited.attempt(request, true), Some(RequestClass::Library));
        }
        assert!(limited.attempt(request, true).is_none());
        let mut bytes = [0; 18];
        bytes[14..].copy_from_slice(&(192u32 * 1024).to_le_bytes());
        assert!(!budget.receive_library("BINARY", "", &bytes));
        assert!(budget.receive_library("SCRIPT", "", &bytes));
        assert!(budget.receive_library("SCRIPT", "", &bytes));
        assert!(!budget.receive_library("RESOURCE", "x", &[]));
        assert!(budget.attempt(request, true).is_none());
        assert!(budget.attempt(MODULE, true).is_some());
    }

    #[test]
    fn thumbnails_share_the_icon_byte_budget_and_reject_active_content() {
        let request = "XTHUMB https://assets.example.org/images/thumbnail.png";
        let mut budget = ResourceBudget::default();
        for bad in ["?session=foo", "#bar", "%20"] {
            assert_eq!(
                budget.attempt(&alloc::format!("{request}{bad}"), true),
                None
            );
        }
        assert_eq!(budget.attempt(request, false), None);
        for _ in 0..6 {
            assert_eq!(budget.attempt(request, true), Some(RequestClass::Thumbnail));
        }
        assert_eq!(budget.attempt(request, true), None);
        for mime in ["image/webp", "image/jpeg", "image/png"] {
            assert!(budget.receive_thumbnail("BINARY", mime, 32 * 1024));
        }
        assert!(budget.receive_icon("BINARY", "image/svg+xml", 32 * 1024));
        assert!(!budget.receive_thumbnail("BINARY", "image/png", 1));
        let mut budget = ResourceBudget::default();
        assert!(!budget.receive_thumbnail("BINARY", "image/svg+xml", 12));
        assert!(!budget.receive_thumbnail("SCRIPT", "image/png", 12));
        assert!(!budget.receive_thumbnail("BINARY", "image/webp", 32 * 1024 + 1));
        assert!(!budget.receive_thumbnail("BINARY", "image/webp", usize::MAX));
        assert_eq!(budget.attempt(request, true), None);
    }

    #[test]
    fn icon_requests_stop_at_the_path_count_and_size_limits() {
        let mut budget = ResourceBudget::default();
        let icon = "ICON https://example.org/icons/menu.svg";
        for bad in [
            "ICON https://example.org/a.js",
            "ICON https://example.org/a?user.svg",
            "ICON https://example.org/1%2F2.svg",
            "ICON http://example.org/menu.svg",
        ] {
            assert!(budget.attempt(bad, true).is_none());
        }
        for _ in 0..SMALL_ASSETS {
            assert_eq!(budget.attempt(icon, false), Some(RequestClass::Icon));
        }
        assert!(budget.attempt(icon, true).is_none());
        let mut budget = ResourceBudget::default();
        assert!(!budget.receive_icon("RESOURCE", "1", 10));
        assert!(!budget.receive_icon("BINARY", "image/png", 100));
        assert!(budget.receive_icon("BINARY", "image/svg+xml", 32 * 1024));
        assert!(!budget.receive_icon("BINARY", "image/svg+xml", 32 * 1024 + 1));
        assert!(!budget.receive_icon("BINARY", "image/svg+xml", usize::MAX));
        assert!(budget.attempt(icon, false).is_none());
        assert!(budget.attempt(MODULE, true).is_some());
    }

    #[test]
    fn component_styles_share_the_small_asset_budget_with_icons() {
        let mut budget = ResourceBudget::default();
        let style = "STYLE https://example.org/dialog.css";
        assert!(budget.attempt(style, true).is_none());
        assert!(budget.attempt(MODULE, true).is_some());
        assert!(budget.attempt(style, false).is_none());
        assert!(budget
            .attempt("STYLE https://example.org/a.js", true)
            .is_none());
        assert!(budget
            .attempt("STYLE https://example.org/a?q=a.css", true)
            .is_none());
        assert_eq!(
            budget.attempt(style, true),
            Some(RequestClass::ComponentStyle)
        );
        assert!(budget.receive_style("RESOURCE", ".x{color:red}", &[]));
        let mut packed = [0; 18];
        packed[14..].copy_from_slice(&32768u32.to_le_bytes());
        assert!(!budget.receive_style("SCRIPT", "", &packed));
        assert!(budget.receive_style("SHEET", "", &packed));
        for _ in 0..2 {
            assert!(budget.receive_icon("BINARY", "image/svg+xml", 32768));
        }
        assert!(!budget.receive_style("SHEET", "", &packed));
        assert!(budget
            .attempt("ICON https://example.org/next.svg", true)
            .is_none());
        assert!(budget
            .attempt("CSS https://example.org/base.css", true)
            .is_some());
    }

    #[test]
    fn modules_have_bounded_paths_count_and_unpacked_bytes() {
        let mut budget = ResourceBudget::default();
        assert!(budget.attempt(MODULE, false).is_none());
        for bad in [
            "MODULE http://example.org/app.js",
            "MODULE https://example.org/app.js?query.js",
            "MODULE https://example.org/%2fapp.js",
            "MODULE https://example.org/app.svg",
            "MODULE https://example.org/api#app.js",
        ] {
            assert!(budget.attempt(bad, true).is_none());
        }
        for _ in 0..MODULES {
            assert_eq!(budget.attempt(MODULE, true), Some(RequestClass::Module));
        }
        assert!(budget.attempt(MODULE, true).is_none());
        let mut budget = ResourceBudget::default();
        assert!(!budget.receive_module("SHEET", "x", &[]));
        assert!(!budget.receive_module("SCRIPT", "", &[1; 16]));
        let mut packed = [0; 128];
        packed[124..].copy_from_slice(&(MODULE_SIZE as u32).to_le_bytes());
        assert!(budget.receive_module("RESOURCE", "one", &[]));
        assert!(budget.receive_module("SCRIPT", "", &packed));
        assert!(budget.receive_module("SCRIPT", "", &packed));
        assert!(budget.receive_module("SCRIPT", "", &packed));
        assert!(!budget.receive_module("SCRIPT", "", &packed));
        assert!(budget.attempt(MODULE, true).is_none());
        assert!(budget.attempt("IMAGE a", false).is_some());
        packed[124..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!ResourceBudget::default().receive_module("SCRIPT", "", &packed));
    }
}
