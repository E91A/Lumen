#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Nonce {
    bytes: [u8; 96],
    len: u8,
}

impl Default for Nonce {
    fn default() -> Self {
        Self {
            bytes: [0; 96],
            len: 0,
        }
    }
}

impl Nonce {
    pub fn new(value: &str) -> Option<Self> {
        let unpadded = value.trim_end_matches('=');
        if unpadded.is_empty()
            || value.len() > 96
            || value.len() - unpadded.len() > 2
            || !unpadded
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'-' | b'_'))
        {
            return None;
        }
        let mut nonce = Self::default();
        nonce.bytes[..value.len()].copy_from_slice(value.as_bytes());
        nonce.len = value.len() as u8;
        Some(nonce)
    }

    pub fn present(&self) -> bool {
        self.len != 0
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct List {
    pub same: bool,
    pub data: bool,
    pub inline: bool,
    pub eval: bool,
    pub complex: bool,
    pub nonce: Nonce,
}

impl List {
    pub fn unrestricted() -> Self {
        Self {
            same: true,
            data: true,
            inline: true,
            eval: true,
            ..Self::default()
        }
    }

    pub fn parse<'a>(host: &str, tokens: impl Iterator<Item = &'a str>) -> Self {
        let mut result = Self::default();
        for token in tokens {
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "'self'" | "*" | "https:" => result.same = true,
                "data:" => result.data = true,
                "'unsafe-inline'" => result.inline = true,
                "'unsafe-eval'" => result.eval = true,
                "'report-sample'" | "'wasm-unsafe-eval'" | "'none'" => (),
                _ if lower.starts_with("'nonce-") && token.ends_with('\'') => {
                    if let Some(value) = Nonce::new(&token[7..token.len() - 1]) {
                        if result.nonce.present() {
                            result.complex = true;
                        }
                        result.nonce = value;
                    } else {
                        result.complex = true;
                    }
                }
                _ if token.starts_with('\'') => result.complex = true,
                _ if same_origin(host, &lower) => result.same = true,
                _ => (),
            }
        }
        result.inline &= !result.complex && !result.nonce.present();
        result
    }
}

fn same_origin(host: &str, source: &str) -> bool {
    let source = source.strip_prefix("https://").unwrap_or(source);
    let source = source.strip_suffix(":443").unwrap_or(source);
    if let Some(domain) = source.strip_prefix("*.") {
        return !domain.is_empty()
            && host
                .strip_suffix(domain)
                .is_some_and(|p| p.len() > 1 && p.ends_with('.'));
    }
    source == host
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_same_origin_or_label_boundary() {
        for source in [
            "*.example.org",
            "https://www.example.org:443",
            "https://*.example.org",
        ] {
            assert!(same_origin("www.example.org", source));
        }
        for source in [
            "*.example.org",
            "https://*.evil-example.org",
            "*.ample.org",
            "*.org:444",
            "https://example.org/a",
            "https://example.org@bad.org",
            "http://example.org",
            "example.org:*",
        ] {
            assert!(!same_origin("example.org", source), "{source}");
        }
    }
}
