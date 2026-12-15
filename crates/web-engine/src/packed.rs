use super::stylesheet::Rules;
use alloc::{string::String, vec::Vec};
use miniz_oxide::inflate::{
    core::{decompress, DecompressorOxide},
    TINFLStatus,
};

const WINDOW: usize = 32768;
pub(super) use member::SCRIPT_LIMIT;
const LIMIT: usize = 2 * 1024 * 1024;
type Result<T> = core::result::Result<T, &'static str>;
const INVALID: &str = "Malformed gzip member";
const TOO_LARGE: &str = "Resource limit exceeded";

#[path = "../../internet/src/http/member.rs"]
mod member;

pub fn script(bytes: &[u8], destination: &mut [u8]) -> Option<usize> {
    use miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    if bytes.len() > member::SCRIPT_WIRE_LIMIT {
        return None;
    }
    let input = member::member(bytes, SCRIPT_LIMIT).ok()?;
    if input.size == 0 || destination.len() != input.size + 1 {
        return None;
    }
    let mut decoder = DecompressorOxide::new();
    let (status, used, written) = decompress(
        &mut decoder,
        input.deflated,
        destination,
        0,
        TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
    );
    if status != TINFLStatus::Done || used != input.deflated.len() || written != input.size {
        return None;
    }
    let source = &destination[..written];
    if source.contains(&0)
        || crc32fast::hash(source) != input.crc
        || core::str::from_utf8(source).is_err()
    {
        return None;
    }
    destination[written] = 0;
    Some(written)
}

pub fn stylesheet_bytes(bytes: &[u8], mut visit: impl FnMut(&[u8])) -> Option<()> {
    if bytes.len() > 384 * 1024 {
        return None;
    }
    let input = member::member(bytes, LIMIT).ok()?;
    stream(input, |_, chunk| {
        visit(chunk);
        Some(())
    })
}

pub fn sheet(bytes: &[u8], keys: &str, limit: usize) -> Option<(String, bool)> {
    if bytes.len() > 384 * 1024 {
        return None;
    }
    let input = member::member(bytes, LIMIT).ok()?;
    let mut rules = Rules::with_limit(keys, limit)?;
    stream(input, |_, chunk| rules.push(chunk))?;
    let limited = rules.limited();
    Some((rules.finish()?, limited))
}

pub fn script_slice(bytes: &[u8], offset: usize, output: &mut [u8]) -> Option<()> {
    if bytes.len() > member::SCRIPT_WIRE_LIMIT || output.is_empty() {
        return None;
    }
    let input = member::member(bytes, SCRIPT_LIMIT).ok()?;
    let end = offset.checked_add(output.len())?;
    if end > input.size {
        return None;
    }
    stream(input, |start, chunk| {
        let lo = offset.max(start);
        let hi = end.min(start + chunk.len());
        if lo < hi {
            output[lo - offset..hi - offset].copy_from_slice(&chunk[lo - start..hi - start]);
        }
        Some(())
    })?;
    core::str::from_utf8(output).ok()?;
    (!output.contains(&0)).then_some(())
}

fn stream(
    input: member::Member<'_>,
    mut visit: impl FnMut(usize, &[u8]) -> Option<()>,
) -> Option<()> {
    let mut window = Vec::new();
    window.try_reserve_exact(WINDOW).ok()?;
    window.resize(WINDOW, 0);
    let mut decoder = DecompressorOxide::new();
    let mut hash = crc32fast::Hasher::new();
    let (mut consumed, mut written) = (0, 0);
    loop {
        let (status, n, len) =
            decompress(&mut decoder, &input.deflated[consumed..], &mut window, 0, 0);
        written += len;
        consumed += n;
        if written > input.size || consumed > input.deflated.len() {
            return None;
        }
        let chunk = &window[..len];
        hash.update(chunk);
        visit(written - len, chunk)?;
        match status {
            TINFLStatus::HasMoreOutput if len == WINDOW => continue,
            TINFLStatus::Done if consumed == input.deflated.len() && written == input.size => break,
            _ => return None,
        }
    }
    if hash.finalize() != input.crc {
        return None;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec;

    fn filter(bytes: &[u8], keys: &str) -> Option<String> {
        let (text, limited) = sheet(bytes, keys, 160 * 1024)?;
        assert!(!limited);
        Some(text)
    }

    #[test]
    fn truncated_styles_still_require_a_complete_verified_gzip_member() {
        let mut large = gzip(("p{x:y}".repeat(30000) + "p{font-size:24px}").as_bytes());
        let (text, limited) = sheet(&large, "p", 160 * 1024).unwrap();
        assert!(limited);
        assert!(text.ends_with("p{x:y}"));
        let (more, limited) = sheet(&large, "p", 320 * 1024).unwrap();
        assert!(!limited);
        assert!(more.ends_with("p{font-size:24px}"));
        assert!(sheet(&large, "p", 320 * 1024 + 1).is_none());
        assert!(sheet(&large, "p", 0).is_none());
        let end = large.len();
        large[end - 6] ^= 1;
        assert!(sheet(&large, "p", 160 * 1024).is_none());
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut v = b"\x1f\x8b\x08\0\0\0\0\0\0\xff".to_vec();
        v.extend_from_slice(&compress_to_vec(bytes, 6));
        v.extend_from_slice(&crc32fast::hash(bytes).to_le_bytes());
        v.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        v
    }

    #[test]
    fn javascript_requires_exact_length_utf8_complete_input_and_crc() {
        let mut output = alloc::vec![0; SCRIPT_LIMIT+1];
        let mut input = alloc::vec![b' '; SCRIPT_LIMIT];
        input[..9].copy_from_slice(b"let x=1; ");
        let member = gzip(&input);
        assert_eq!(script(&member, &mut output), Some(SCRIPT_LIMIT));
        assert_eq!(&output[..SCRIPT_LIMIT], input);
        assert_eq!(output[SCRIPT_LIMIT], 0);
        assert!(script(&member, &mut output[..SCRIPT_LIMIT]).is_none());
        let mut corrupt = member.clone();
        corrupt[member.len() - 8] ^= 0x80;
        assert!(script(&corrupt, &mut output).is_none());
        let mut extra = member.clone();
        extra.insert(member.len() - 8, 0x12);
        assert!(script(&extra, &mut output).is_none());
        assert!(script(&[member.clone(), member].concat(), &mut output).is_none());
        for body in [b"hi\0!".as_slice(), b"\xfe\xff", b""] {
            assert!(script(&gzip(body), &mut output[..body.len() + 1]).is_none());
        }
    }

    #[test]
    fn archived_function_source_is_exact_across_window_boundaries() {
        let code = "function f(){ return 'été 東京' }".as_bytes();
        let mut input = alloc::vec![b' '; 3*WINDOW];
        let offset = WINDOW - 5;
        input[offset..offset + code.len()].copy_from_slice(code);
        let mut payload = gzip(&input);
        let mut result = alloc::vec![0;code.len()];
        assert_eq!(script_slice(&payload, offset, &mut result), Some(()));
        assert_eq!(result, code);
        assert!(script_slice(&payload, usize::MAX, &mut result).is_none());
        assert!(script_slice(&payload, input.len() - 1, &mut result).is_none());
        assert!(script_slice(&payload, 0, &mut []).is_none());
        let mid = offset + code.iter().position(|&b| b >= 128).unwrap() + 1;
        assert!(script_slice(&payload, mid, &mut result).is_none());
        let crc = payload.len() - 8;
        payload[crc] ^= 1;
        assert!(script_slice(&payload, offset, &mut result).is_none());
    }

    #[test]
    fn megabyte_styles_with_late_selectors_and_live_class_changes() {
        let mut css = String::from("/* compiled CSS } { */@charset \"UTF-8\";@media screen{");
        for i in 0..36000 {
            css.push_str(&alloc::format!(
                ".example{i}{{margin:0 12px;color:#0f3758}}"
            ));
        }
        css.push_str("p.visible{display:flex}}.later{color:red}");
        assert!(css.len() > 1024 * 1024 && css.len() < LIMIT);
        let source = gzip(css.as_bytes());
        assert_eq!(
            filter(&source, "p\n.visible").unwrap(),
            "@media screen{p.visible{display:flex}}"
        );
        assert_eq!(filter(&source, ".later").unwrap(), ".later{color:red}");
    }

    #[test]
    fn sizes_at_window_edges_and_corrupt_streams() {
        for n in [WINDOW - 1, WINDOW, WINDOW + 1, 2 * WINDOW, LIMIT, LIMIT + 1] {
            let mut data = alloc::vec![b' ';n-6];
            data.extend_from_slice(b"p{x:y}");
            let compressed = gzip(&data);
            if n <= LIMIT {
                assert_eq!(filter(&compressed, "p").unwrap().trim(), "p{x:y}");
            } else {
                assert!(filter(&compressed, "p").is_none());
            }
        }
        let clear = b"main {color:red}";
        let good = gzip(clear);
        for i in 0..good.len() {
            assert!(filter(&good[..i], "main").is_none());
        }
        let mut bad = good.clone();
        bad[good.len() - 8] ^= 1;
        assert!(filter(&bad, "main").is_none());
        bad = good.clone();
        bad[good.len() - 4] ^= 1;
        assert!(filter(&bad, "main").is_none());
        let mut extra = good.clone();
        extra.insert(good.len() - 8, 0);
        assert!(filter(&extra, "main").is_none());
        assert!(filter(&[good.clone(), good].concat(), "main").is_none());
    }
}
