use crate::packed;
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
    Engine,
};
use sha2::{Digest, Sha256, Sha384, Sha512};

#[derive(Ord, PartialOrd, Eq, PartialEq, Clone, Copy)]
enum Hash {
    Sha256,
    Sha384,
    Sha512,
}

fn entry(token: &str) -> Option<(Hash, &str)> {
    let pair = token.split_once('?').map_or(token, |(left, _)| left);
    let (name, encoded) = pair.split_once('-')?;
    let algorithm = match name {
        "sha256" => Hash::Sha256,
        "sha384" => Hash::Sha384,
        "sha512" => Hash::Sha512,
        _ => return None,
    };
    Some((algorithm, encoded))
}

fn matches(encoded: &str, expected: &[u8]) -> bool {
    if encoded.len() > 88 || encoded.len() < 43 {
        return false;
    }
    let mut buffer = [0; 88];
    for (out, ch) in buffer.iter_mut().zip(encoded.bytes()) {
        *out = match ch {
            b'-' => b'+',
            b'_' => b'/',
            b => b,
        }
    }
    let engine = if encoded.ends_with('=') {
        &STANDARD
    } else {
        &STANDARD_NO_PAD
    };
    let mut decoded = [0; 66];
    engine
        .decode_slice(&buffer[..encoded.len()], &mut decoded)
        .is_ok_and(|n| &decoded[..n] == expected)
}

fn verify_with<D: Digest>(data: &[u8], compressed: bool, metadata: &str, algorithm: Hash) -> bool {
    let mut hash = D::new();
    if compressed {
        if packed::stylesheet_bytes(data, |chunk| hash.update(chunk)).is_none() {
            return false;
        }
    } else {
        hash.update(data);
    }
    let expected = hash.finalize();
    metadata
        .split_ascii_whitespace()
        .filter_map(entry)
        .any(|(kind, value)| kind == algorithm && matches(value, &expected))
}

pub fn verify(data: &[u8], compressed: bool, metadata: &str) -> bool {
    if metadata.len() > 4096 || !metadata.is_ascii() || data.len() > crate::packed::SCRIPT_LIMIT {
        return false;
    }
    let strongest = metadata
        .split_ascii_whitespace()
        .filter_map(entry)
        .map(|(method, _)| method)
        .max();
    match strongest {
        Some(algorithm @ Hash::Sha256) => {
            verify_with::<Sha256>(data, compressed, metadata, algorithm)
        }
        Some(algorithm @ Hash::Sha384) => {
            verify_with::<Sha384>(data, compressed, metadata, algorithm)
        }
        Some(algorithm @ Hash::Sha512) => {
            verify_with::<Sha512>(data, compressed, metadata, algorithm)
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use miniz_oxide::deflate::compress_to_vec;

    #[test]
    fn checks_strongest_supported_digest_without_downgrade() {
        let text = "Résumé.\n".as_bytes();
        let short = format!("sha256-{}", STANDARD.encode(Sha256::digest(text)));
        let long = format!("sha512-{}", STANDARD.encode(Sha512::digest(text)));
        assert!(verify(text, false, &short));
        assert!(verify(text, false, &long));
        assert!(verify(text, false, &format!("sha512-bad {short} {long}")));
        assert!(!verify(text, false, &format!("sha512-bad {short}")));
        assert!(!verify(text, false, &format!("{short} sha384-AAAA")));
        assert!(!verify(b"wrong", false, &long));
        assert!(!verify(text, false, "md5-unknown"));
        assert!(!verify(text, false, ""));
        assert!(!verify(text, false, &"x".repeat(4097)));
        assert!(verify(
            b"abc",
            false,
            "sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0="
        ));
        assert!(verify(
            b"abc",
            false,
            "sha256-ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
        ));
    }

    #[test]
    fn checks_all_decompressed_styles_before_selector_filtering() {
        let text = ".absent{color:blue}".repeat(8192);
        let mut archive = b"\x1f\x8b\x08\0\0\0\0\0\0\xff".to_vec();
        archive.extend_from_slice(&compress_to_vec(text.as_bytes(), 6));
        archive.extend_from_slice(&crc32fast::hash(text.as_bytes()).to_le_bytes());
        archive.extend_from_slice(&(text.len() as u32).to_le_bytes());
        let hash = format!(
            "sha384-{}",
            STANDARD.encode(Sha384::digest(text.as_bytes()))
        );
        assert!(verify(&archive, true, &hash));
        assert!(!verify(&archive, false, &hash));
        assert!(!verify(
            &archive,
            true,
            &format!("sha384-{}", STANDARD.encode(Sha384::digest(b"")))
        ));
        let last = archive.len() - 8;
        archive[last] ^= 1;
        assert!(!verify(&archive, true, &hash));
    }
}
