use super::pe;
use sha2::{Digest, Sha256};

const SIGNATURES: &[[u8; 32]] = include!("../../assets/security/signatures.rs");
pub const SIGNATURE_COUNT: usize = SIGNATURES.len();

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
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    fn accepted(hash: [u8; 32]) -> Result<Self, pe::Error> {
        if SIGNATURES.binary_search(&hash).is_ok() {
            return Err(pe::Error::Blocked);
        }
        Ok(Self(hash))
    }

    pub fn check(bytes: &[u8]) -> Result<Self, pe::Error> {
        if bytes.is_empty() {
            return Err(pe::Error::Truncated);
        }
        Self::accepted(Sha256::digest(bytes).into())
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
        for hash in SIGNATURES {
            assert_eq!(Fingerprint::accepted(*hash), Err(pe::Error::Blocked));
        }
    }

    #[test]
    fn approval_is_bound_to_the_exact_program() {
        let checked = Fingerprint::check(b"first").unwrap();
        assert_eq!(checked.verify(b"first"), Ok(()));
        assert_eq!(checked.verify(b"second"), Err(pe::Error::Integrity));
    }
}
