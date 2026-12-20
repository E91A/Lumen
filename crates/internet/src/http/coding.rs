use super::{Result, INVALID, TOO_LARGE};
use alloc::vec::Vec;
use miniz_oxide::inflate::{
    core::{decompress, inflate_flags::*, DecompressorOxide},
    TINFLStatus,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Coding {
    #[default]
    Identity,
    Gzip,
    Zlib,
}

impl Coding {
    pub fn parse(token: &str) -> Result<Self> {
        if token.eq_ignore_ascii_case("gzip") || token.eq_ignore_ascii_case("x-gzip") {
            Ok(Self::Gzip)
        } else if token.eq_ignore_ascii_case("deflate") {
            Ok(Self::Zlib)
        } else if token.eq_ignore_ascii_case("identity") {
            Ok(Self::Identity)
        } else {
            Err("Unsupported page compression.")
        }
    }

    pub fn decode(self, body: Vec<u8>, limit: usize) -> Result<Vec<u8>> {
        if body.len() > limit {
            return Err(TOO_LARGE);
        }
        match self {
            Self::Identity => Ok(body),
            Self::Gzip => gzip(&body, limit),
            Self::Zlib => inflate(&body, None, limit),
        }
    }
}

fn gzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>> {
    let member = super::member::member(bytes, limit)?;
    let decoded = inflate(member.deflated, Some(member.size), limit)?;
    if crc32fast::hash(&decoded) != member.crc {
        return Err(INVALID);
    }
    Ok(decoded)
}

fn inflate(data: &[u8], expected: Option<usize>, limit: usize) -> Result<Vec<u8>> {
    let mut decoder = DecompressorOxide::new();
    let mut flags = TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    if expected.is_none() {
        flags |= TINFL_FLAG_PARSE_ZLIB_HEADER;
    }

    let cap = expected.unwrap_or(limit).checked_add(1).ok_or(TOO_LARGE)?;
    let mut target = if expected.is_some() {
        cap
    } else {
        data.len().saturating_mul(2).max(4096).min(cap)
    };
    let mut out = Vec::new();
    let (mut consumed, mut written) = (0, 0);
    loop {
        out.try_reserve_exact(target - out.len())
            .map_err(|_| TOO_LARGE)?;
        out.resize(target, 0);
        let (status, n, len) =
            decompress(&mut decoder, &data[consumed..], &mut out, written, flags);
        consumed += n;
        written += len;
        if written >= cap {
            return Err(TOO_LARGE);
        }
        match status {
            TINFLStatus::Done
                if consumed == data.len() && expected.is_none_or(|n| n == written) =>
            {
                out.truncate(written);
                return Ok(out);
            }
            TINFLStatus::HasMoreOutput if target < cap => {
                target = (target * 2).min(cap);
            }
            _ => return Err(INVALID),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::BODY_LIMIT;
    use alloc::vec;
    use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};

    const GZIP: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 243, 72, 205, 201, 201, 87, 240, 41, 205, 77, 205, 83,
        228, 2, 0, 27, 254, 175, 40, 13, 0, 0, 0,
    ];
    const ZLIB: &[u8] = &[
        120, 156, 243, 72, 205, 201, 201, 87, 240, 41, 205, 77, 205, 83, 228, 2, 0, 32, 81, 4, 65,
    ];

    #[test]
    fn exact_single_stream_with_integrity_and_size_checks() {
        for (coding, source) in [(Coding::Gzip, GZIP), (Coding::Zlib, ZLIB)] {
            let decode = |s: &[u8]| coding.decode(s.to_vec(), BODY_LIMIT);
            assert_eq!(decode(source).unwrap(), b"Hello Lumen!\n");
            for i in 0..source.len() {
                assert!(decode(&source[..i]).is_err());
            }
            let mut damaged = source.to_vec();
            *damaged.last_mut().unwrap() ^= 1;
            assert!(decode(&damaged).is_err());
            assert!(decode(&[source, source].concat()).is_err());
            assert!(decode(&[source, &[0]].concat()).is_err());
        }
        let mut bad_crc = GZIP.to_vec();
        bad_crc[GZIP.len() - 8] ^= 0x40;
        assert!(gzip(&bad_crc, BODY_LIMIT).is_err());
        assert!(Coding::Zlib
            .decode(compress_to_vec(b"raw deflate", 6), BODY_LIMIT)
            .is_err());
    }

    #[test]
    fn optional_header_fields_do_not_change_page_data() {
        let mut header = GZIP[..10].to_vec();
        header[3] = 0x1f;
        header.extend_from_slice(b"\x03\0abcindex.htm\0comment\0");
        header.extend_from_slice(&(crc32fast::hash(&header) as u16).to_le_bytes());
        header.extend_from_slice(&GZIP[10..]);
        assert_eq!(gzip(&header, BODY_LIMIT).unwrap(), b"Hello Lumen!\n");
        header[4] ^= 1;
        assert!(gzip(&header, BODY_LIMIT).is_err());
        header[10..12].fill(0xff);
        assert!(gzip(&header, BODY_LIMIT).is_err());
        header[3] = 0x20;
        assert!(gzip(&header, BODY_LIMIT).is_err());
        header[3] = 0x08;
        header[10..].fill(1);
        assert!(gzip(&header, BODY_LIMIT).is_err());
    }

    #[test]
    fn compressed_and_expanded_sizes_obey_the_callers_limit() {
        for limit in [1024, 32768, 160 * 1024] {
            let buffer = vec![b'x'; limit + 1];
            let encoded = compress_to_vec_zlib(&buffer, 6);
            assert!(encoded.len() < limit);
            assert_eq!(Coding::Zlib.decode(encoded.clone(), limit), Err(TOO_LARGE));
            assert_eq!(Coding::Zlib.decode(encoded, limit + 1).unwrap(), buffer);
        }
    }

    #[test]
    fn cap_applies_to_expanded_bytes_and_stored_size_is_untrusted() {
        for size in [0, 1, 4096, 65537, BODY_LIMIT, BODY_LIMIT + 1] {
            let clear = vec![b'a'; size];
            let encoded = compress_to_vec_zlib(&clear, 6);
            let mut member = GZIP[..10].to_vec();
            member.extend_from_slice(&compress_to_vec(&clear, 6));
            member.extend_from_slice(&crc32fast::hash(&clear).to_le_bytes());
            member.extend_from_slice(&(size as u32).to_le_bytes());
            for result in [
                Coding::Zlib.decode(encoded, BODY_LIMIT),
                gzip(&member, BODY_LIMIT),
            ] {
                if size > BODY_LIMIT {
                    assert_eq!(result, Err(TOO_LARGE));
                } else {
                    assert_eq!(result.unwrap(), clear);
                }
            }
            member.truncate(member.len() - 4);
            member.extend_from_slice(&(u32::from(size == 0)).to_le_bytes());
            assert!(gzip(&member, BODY_LIMIT).is_err());
        }
    }
}
