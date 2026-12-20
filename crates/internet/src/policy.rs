mod sources;
use sources::{List, ScriptProof};

const CSS: u16 = 1;
const INLINE_CSS: u16 = 2;
const DATA_CSS: u16 = 4;
const IMAGE: u16 = 8;
const DATA_IMAGE: u16 = 16;
const SCRIPT: u16 = 32;
const INLINE_SCRIPT: u16 = 64;
const DATA_SCRIPT: u16 = 128;
const FETCH: u16 = 256;
const EVALUATE: u16 = 512;
const HASH: u16 = 1024;
const WORKER_BLOB: u16 = 2048;
const VALID: u16 = 4095;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Protection {
    flags: u16,
    proof: ScriptProof,
}

impl Protection {
    pub(super) fn passive() -> Self {
        Self {
            flags: CSS | INLINE_CSS | DATA_CSS | IMAGE | DATA_IMAGE,
            proof: ScriptProof::default(),
        }
    }

    pub(super) fn without_scripts(self) -> Self {
        Self {
            flags: self.flags & Self::passive().flags,
            proof: ScriptProof::default(),
        }
    }

    pub fn flags(self) -> u16 {
        self.flags
    }

    pub fn proof(&self) -> &str {
        self.proof.as_str()
    }

    pub fn scripts(&self) -> bool {
        self.proof.present() || self.flags & (SCRIPT | INLINE_SCRIPT | DATA_SCRIPT) != 0
    }

    pub fn images(self) -> bool {
        self.flags & (IMAGE | DATA_IMAGE) != 0
    }

    pub fn decode(header: &str) -> Option<Self> {
        let (mask, value) = header.split_once('\t')?;
        let flags = mask.parse::<u16>().ok().filter(|n| n & !VALID == 0)?;
        if flags & INLINE_SCRIPT != 0 && !value.is_empty() {
            return None;
        }
        let proof = if flags & HASH != 0 {
            ScriptProof::digest(value)?
        } else if value.is_empty() {
            ScriptProof::default()
        } else {
            ScriptProof::nonce(value)?
        };
        let policy = Self { flags, proof };
        (flags & WORKER_BLOB == 0 || policy.scripts()).then_some(policy)
    }

    pub fn permits(&self, request: &str, enabled: bool) -> bool {
        let op = request.split_once(' ').map(|p| p.0);
        let bit = match op {
            Some("CSS") => CSS,
            Some("STYLE") if enabled => CSS,
            Some("IMAGE" | "ICON") => IMAGE,
            Some("SCRIPT" | "MODULE") if enabled => SCRIPT,
            Some("FETCH" | "XCATALOG") if enabled && self.scripts() => FETCH,
            _ => return false,
        };
        self.flags & bit != 0
    }

    pub(super) fn compile(host: &str, header: &str) -> Option<Self> {
        if header.is_empty() || header.contains(',') || !header.is_ascii() {
            return None;
        }
        let (mut default, mut style, mut style_attr, mut style_elem) = (None, None, None, None);
        let (mut script, mut image, mut connect) = (None, None, None);
        let mut override_script = false;
        let mut worker = None;
        for directive in header.split(';') {
            let mut tokens = directive.split_ascii_whitespace();
            let Some(name) = tokens.next() else {
                continue;
            };
            let destination = match name.to_ascii_lowercase().as_str() {
                "default-src" => &mut default,
                "style-src" => &mut style,
                "style-src-attr" => &mut style_attr,
                "style-src-elem" => &mut style_elem,
                "script-src" => &mut script,
                "script-src-elem" | "script-src-attr" => {
                    override_script = true;
                    continue;
                }
                "img-src" => &mut image,
                "connect-src" => &mut connect,
                "worker-src" => {
                    let mut allow = false;
                    for token in tokens {
                        if token.eq_ignore_ascii_case("'none'") {
                            allow = false;
                            break;
                        }
                        allow |= token.eq_ignore_ascii_case("blob:");
                    }
                    if worker.replace(allow).is_some() {
                        return None;
                    }
                    continue;
                }

                "form-action"
                | "upgrade-insecure-requests"
                | "block-all-mixed-content"
                | "object-src"
                | "frame-src"
                | "child-src"
                | "media-src"
                | "manifest-src"
                | "font-src"
                | "frame-ancestors"
                | "base-uri"
                | "report-to"
                | "report-uri"
                | "prefetch-src" => continue,
                _ => return None,
            };
            if destination.replace(List::parse(host, tokens)).is_some() {
                return None;
            }
        }
        let fallback = default.unwrap_or(List::unrestricted());
        let styles = style.unwrap_or(fallback);
        let sheet = style_elem.unwrap_or(styles);
        let inline = style_attr.unwrap_or(styles).inline && sheet.inline;
        let pictures = image.unwrap_or(fallback);
        let scripts = script.unwrap_or(fallback);
        let mut flags = 0;
        if sheet.same {
            flags |= CSS;
        }
        if sheet.data {
            flags |= DATA_CSS;
        }
        if inline {
            flags |= INLINE_CSS;
        }
        if pictures.same {
            flags |= IMAGE;
        }
        if pictures.data {
            flags |= DATA_IMAGE;
        }

        let mut proof = ScriptProof::default();
        if !override_script && !scripts.complex {
            if scripts.eval {
                flags |= EVALUATE;
            }
            if scripts.same {
                flags |= SCRIPT;
            }
            if scripts.inline {
                flags |= INLINE_SCRIPT;
            }
            if scripts.data {
                flags |= DATA_SCRIPT;
            }
            if connect.unwrap_or(fallback).same {
                flags |= FETCH;
            }
            if scripts.hash {
                flags |= HASH;
            }
            proof = scripts.proof;
        }
        let mut policy = Self { flags, proof };
        if worker == Some(true) && policy.scripts() {
            policy.flags |= WORKER_BLOB;
        }
        Some(policy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOST: &str = "www.example.org";

    fn policy(header: &str) -> Protection {
        Protection::compile(HOST, header).unwrap()
    }

    #[test]
    fn local_workers_need_script_authority_and_explicit_blob_permission() {
        let p = policy("default-src 'none'; script-src 'nonce-abc'; worker-src 'self' BLOB:");
        assert_eq!(p.flags(), WORKER_BLOB);
        assert!(p.scripts());
        assert_eq!(Protection::decode("2048\tabc"), Some(p));
        assert_eq!(p.without_scripts().flags() & WORKER_BLOB, 0);
        assert!(!p.permits("WORKER https://www.example.org/w.js", true));
        assert!(!p.permits("FETCH /api", true));
        for header in [
            "script-src 'none'; worker-src blob:",
            "default-src *; worker-src 'none'",
            "worker-src blob: 'none'",
            "worker-src 'self' https:",
            "worker-src blob:other",
            "child-src blob:",
            "default-src blob: https:",
        ] {
            assert_eq!(policy(header).flags() & WORKER_BLOB, 0);
        }
        assert!(Protection::compile(HOST, "worker-src blob:; worker-src 'none'").is_none());
        assert!(Protection::decode("4096\tabc").is_none());
    }

    #[test]
    fn styles_images_and_scripts_are_independent() {
        let p = policy("default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'");
        assert_eq!(p.flags(), INLINE_CSS | IMAGE | DATA_IMAGE);
        assert!(p.permits("IMAGE a", false));
        assert!(p.permits("ICON a", false));
        assert!(!p.permits("CSS a", false));
        assert!(!p.permits("SCRIPT a", true));
        assert!(!p.permits("MODULE a", true));
        let p = policy("default-src 'self'");
        assert_eq!(p.flags(), CSS | IMAGE | SCRIPT | FETCH);
        assert!(p.scripts());
        assert_eq!(p.flags() & (INLINE_SCRIPT | INLINE_CSS | EVALUATE), 0);
        let restricted = policy("style-src 'none'; script-src 'self'; connect-src 'none'");
        assert!(restricted.scripts());
        assert!(restricted.permits("SCRIPT a", true));
        assert!(restricted.permits("MODULE a", true));
        assert!(!restricted.permits("MODULE a", false));
        assert!(!restricted.permits("CSS a", false));
        assert!(!restricted.permits("FETCH a", true));
        assert_eq!(
            restricted.flags() & (INLINE_SCRIPT | INLINE_CSS | EVALUATE),
            0
        );
        assert_eq!(policy("default-src 'none'").flags(), 0);
        assert_eq!(
            policy("default-src 'none'; style-src 'unsafe-inline' 'self'; style-src-attr 'none'")
                .flags(),
            CSS
        );
    }

    #[test]
    fn exact_nonce_does_not_grant_inline_handlers_or_network_access() {
        let p=policy("default-src 'none'; style-src *.example.org data: 'unsafe-inline'; script-src 'unsafe-inline' 'nonce-abc+/def==' 'unsafe-eval'; img-src https://*.example.org");
        assert_eq!(p.proof(), "abc+/def==");
        assert_eq!(p.flags(), CSS | INLINE_CSS | DATA_CSS | IMAGE | EVALUATE);
        assert!(p.scripts());
        assert!(!p.permits("SCRIPT https://www.example.org/app.js", true));
        assert!(!p.permits("FETCH https://www.example.org/api", true));
        assert_eq!(Protection::decode("527\tabc+/def=="), Some(p));
        for value in ["1024\t", "bad\tabc", "1\tabc\tj", "0\t=\n", "1\tA==Z", "1"] {
            assert!(Protection::decode(value).is_none());
        }
    }

    #[test]
    fn a_single_hash_does_not_authorize_other_inline_sources_or_network_access() {
        let proof = "sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=";
        let p = policy(&alloc::format!(
            "default-src 'none'; script-src 'unsafe-inline' '{proof}'"
        ));
        assert_eq!(p.flags(), HASH);
        assert!(p.scripts());
        assert_eq!(p.proof(), proof);
        assert_eq!(
            Protection::decode(&alloc::format!("1024\t{proof}")),
            Some(p)
        );
        assert_eq!(p.without_scripts().proof(), "");
        assert!(!p.without_scripts().scripts());
        assert!(!p.permits("SCRIPT a", true));
        assert!(!p.permits("FETCH a", true));
        for other in [
            "'nonce-x'",
            "'strict-dynamic'",
            "'unsafe-hashes'",
            "'sha256-abc'",
        ] {
            assert!(!policy(&alloc::format!("script-src '{proof}' {other}")).scripts());
        }
        assert!(!policy(&alloc::format!("script-src '{proof}' '{proof}'")).scripts());
        assert!(Protection::decode(&alloc::format!("1088\t{proof}")).is_none());
        assert!(Protection::decode("64\tabc").is_none());
        assert!(Protection::decode("2048\t").is_none());
    }

    #[test]
    fn script_hashes_require_canonical_lengths_and_padding() {
        for (algorithm, size, padding) in [
            ("sha256", 43, "="),
            ("sha384", 64, ""),
            ("sha512", 86, "=="),
        ] {
            let bytes = "A".repeat(size);
            let name = algorithm.to_ascii_uppercase();
            let p = policy(&alloc::format!(
                "script-src 'self' '{name}-{bytes}{padding}'; connect-src 'none'"
            ));
            assert_eq!(
                p.flags() & (HASH | SCRIPT | INLINE_SCRIPT | FETCH),
                HASH | SCRIPT
            );
            assert_eq!(p.proof(), alloc::format!("{algorithm}-{bytes}{padding}"));
            for invalid in [
                alloc::format!("{bytes}{padding}="),
                alloc::format!("&{}{padding}", &bytes[1..]),
                alloc::format!("{}{padding}", &bytes[1..]),
            ] {
                assert!(
                    Protection::decode(&alloc::format!("1024\t{algorithm}-{invalid}")).is_none()
                );
            }
            if !padding.is_empty() {
                assert!(Protection::decode(&alloc::format!(
                    "1024\t{algorithm}-{}B{padding}",
                    &bytes[1..]
                ))
                .is_none());
            }
        }
        let url = "sha256-ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0=";
        assert!(Protection::decode(&alloc::format!("1024\t{url}")).is_some());
        assert!(Protection::decode(&alloc::format!("1024\t{url}?x")).is_none());
    }

    #[test]
    fn content_scripts_can_run_without_dynamic_compilation() {
        let p = policy("script-src 'nonce-abc' 'self'; connect-src 'none'");
        assert!(p.scripts());
        assert_eq!(p.proof(), "abc");
        assert_eq!(p.flags() & (EVALUATE | INLINE_SCRIPT | FETCH), 0);
        assert!(p.permits("SCRIPT https://www.example.org/page.js", true));
        assert!(!p.permits("FETCH https://www.example.org/data", true));
        assert_eq!(
            Protection::decode(&alloc::format!("{}\tabc", p.flags())),
            Some(p)
        );
        let p = policy("script-src 'self' 'wasm-unsafe-eval'");
        assert!(p.scripts());
        assert_eq!(p.flags() & EVALUATE, 0);
        let allowed = policy("script-src 'self' 'unsafe-eval'");
        assert_ne!(allowed.flags() & EVALUATE, 0);
        assert_eq!(allowed.without_scripts().flags() & EVALUATE, 0);
        assert!(!policy("script-src 'unsafe-eval'").scripts());
    }

    #[test]
    fn no_implicit_script_or_connect_privilege() {
        for value in [
            "script-src 'unsafe-eval' 'strict-dynamic' 'nonce-abc'",
            "script-src 'unsafe-inline' 'unsafe-eval' 'sha256-abc'",
            "script-src 'unsafe-eval' 'self'; script-src-attr 'none'",
            "script-src 'nonce-invalid&bad' 'unsafe-eval' 'unsafe-inline'",
            "script-src 'unsafe-eval' 'nonce-A' 'nonce-B'",
        ] {
            assert!(!policy(value).scripts(), "{value}");
        }
        let p = policy("script-src 'self' 'unsafe-eval'; connect-src 'none'");
        assert!(!p.permits("SCRIPT x", false));
        assert!(p.permits("SCRIPT x", true));
        assert!(!p.permits("FETCH x", true));
        assert!(!p.permits("POST x", true));
    }

    #[test]
    fn unimplemented_restrictions_and_multiple_policies_stay_inert() {
        for value in [
            "",
            "sandbox",
            "require-trusted-types-for 'script'",
            "default-src 'self', style-src 'none'",
            "img-src 'self'; img-src 'none'",
            "style-src 'self'; unknown-directive x",
        ] {
            assert!(Protection::compile(HOST, value).is_none(), "{value}");
        }
    }
}
