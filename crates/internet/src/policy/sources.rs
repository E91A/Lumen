#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ScriptProof {
    bytes: [u8; 96],
    len: u8,
}

impl Default for ScriptProof {
    fn default() -> Self {
        Self {
            bytes: [0; 96],
            len: 0,
        }
    }
}

impl ScriptProof {
    pub fn nonce(value: &str) -> Option<Self> {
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
        let mut proof = Self::default();
        proof.bytes[..value.len()].copy_from_slice(value.as_bytes());
        proof.len = value.len() as u8;
        Some(proof)
    }

    pub fn digest(value: &str) -> Option<Self> {
        let (algorithm, encoded) = value.split_once('-')?;
        let bits = encoded.trim_end_matches('=');
        let last = bits.as_bytes().last()?;
        let valid = if algorithm.eq_ignore_ascii_case("sha256") {
            encoded.len() == 44 && bits.len() == 43 && b"AEIMQUYcgkosw048".contains(last)
        } else if algorithm.eq_ignore_ascii_case("sha384") {
            encoded.len() == 64 && bits.len() == 64
        } else if algorithm.eq_ignore_ascii_case("sha512") {
            encoded.len() == 88 && bits.len() == 86 && b"AQgw".contains(last)
        } else {
            false
        };
        if !valid {
            return None;
        }
        let mut proof = Self::nonce(value)?;
        proof.bytes[..6].make_ascii_lowercase();
        Some(proof)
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
    pub proof: ScriptProof,
    pub hash: bool,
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

    fn claim(&mut self, value: Option<ScriptProof>, hash: bool) {
        if let Some(proof) = value.filter(|_| !self.proof.present()) {
            self.proof = proof;
            self.hash = hash;
        } else {
            self.complex = true;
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
                    result.claim(ScriptProof::nonce(&token[7..token.len() - 1]), false);
                }
                _ if lower.starts_with("'sha") && token.ends_with('\'') => {
                    result.claim(ScriptProof::digest(&token[1..token.len() - 1]), true);
                }
                _ if token.starts_with('\'') => result.complex = true,
                _ if same_origin(host, &lower) => result.same = true,
                _ => (),
            }
        }
        result.inline &= !result.complex && !result.proof.present();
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
