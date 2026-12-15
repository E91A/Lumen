use super::pe;
use sha2::{Digest, Sha256};

const SIGNATURES: &[[u8; 32]] = include!("../../assets/security/signatures.rs");
const PUBLISHED: &[[u8; 32]] = include_bytes!(concat!(env!("OUT_DIR"), "/file-signatures.bin"))
    .as_chunks::<32>()
    .0;
pub const SIGNATURE_COUNT: usize = SIGNATURES.len() + PUBLISHED.len();

const fn decode(s: &[u8; 64]) -> [u8; 32] {
    const fn digit(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("invalid SHA-256"),
        }
    }

    let mut digest = [0; 32];
    let mut i = 0;
    while i < 32 {
        digest[i] = (digit(s[2 * i]) << 4) | digit(s[2 * i + 1]);
        i += 1;
    }
    digest
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    digest: [u8; 32],
}

impl Scan {
    pub fn file(bytes: &[u8]) -> Self {
        Self {
            digest: Sha256::digest(bytes).into(),
        }
    }

    pub fn blocked(&self) -> bool {
        SIGNATURES.binary_search(&self.digest).is_ok()
            || PUBLISHED.binary_search(&self.digest).is_ok()
    }

    pub fn hex(&self) -> crate::fixed::Text<64> {
        use core::fmt::Write;
        let mut result = crate::fixed::Text::new();
        for b in self.digest {
            write!(result, "{b:02x}").expect("digest fits in 64 bytes");
        }
        result
    }

    fn approve(self) -> Result<Fingerprint, pe::Error> {
        if self.blocked() {
            return Err(pe::Error::Blocked);
        }
        Ok(Fingerprint(self.digest))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    pub fn check(bytes: &[u8]) -> Result<Self, pe::Error> {
        if bytes.is_empty() {
            return Err(pe::Error::Truncated);
        }
        Scan::file(bytes).approve()
    }

    pub fn verify(&self, bytes: &[u8]) -> Result<(), pe::Error> {
        if Self::check(bytes)? != *self {
            return Err(pe::Error::Integrity);
        }
        Ok(())
    }

    pub(super) fn expected(hash: [u8; 32]) -> Self {
        Self(hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_are_distinct_sorted_and_enforced() {
        assert!(SIGNATURES.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(PUBLISHED.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(SIGNATURES
            .iter()
            .all(|hash| PUBLISHED.binary_search(hash).is_err()));
        assert_eq!(SIGNATURE_COUNT, 6167);
        let mut sha = Sha256::new();
        for hash in PUBLISHED {
            sha.update(hash);
        }
        assert_eq!(
            <[u8; 32]>::from(sha.finalize()),
            decode(b"05285f8c057a7131ea7fe9167090e791ef168ca0b71d48788b3e1ba904feaf79")
        );
        for &digest in SIGNATURES.iter().chain(PUBLISHED) {
            assert_eq!(Scan { digest }.approve(), Err(pe::Error::Blocked));
        }
    }

    #[test]
    fn check_only_does_not_issue_an_approval() {
        let scan = Scan::file(b"abc");
        assert_eq!(
            scan.hex().as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(!scan.blocked());
        assert_eq!(Fingerprint::check(&[]), Err(pe::Error::Truncated));
        assert!(!Scan::file(b"").blocked());
    }

    #[test]
    fn approval_is_bound_to_the_exact_program() {
        let checked = Fingerprint::check(b"first").unwrap();
        assert_eq!(checked.verify(b"first"), Ok(()));
        assert_eq!(checked.verify(b"second"), Err(pe::Error::Integrity));
    }
}
