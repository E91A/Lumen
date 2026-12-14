use super::stylesheet::Rules;
use alloc::{string::String, vec::Vec};
use miniz_oxide::inflate::{
    core::{decompress, DecompressorOxide},
    TINFLStatus,
};

const WINDOW: usize = 32768;
const LIMIT: usize = 2 * 1024 * 1024;
type Result<T> = core::result::Result<T, &'static str>;
const INVALID: &str = "Malformed gzip member";
const TOO_LARGE: &str = "Stylesheet limit exceeded";

#[path = "../../internet/src/http/member.rs"]
mod member;

pub fn filter(bytes: &[u8], keys: &str) -> Option<String> {
    if bytes.len() > 384 * 1024 {
        return None;
    }
    let input = member::member(bytes, LIMIT).ok()?;
    let mut rules = Rules::new(keys)?;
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
        rules.push(chunk)?;
        match status {
            TINFLStatus::HasMoreOutput if len == WINDOW => continue,
            TINFLStatus::Done if consumed == input.deflated.len() && written == input.size => break,
            _ => return None,
        }
    }
    if hash.finalize() != input.crc {
        return None;
    }
    rules.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec;

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut v = b"\x1f\x8b\x08\0\0\0\0\0\0\xff".to_vec();
        v.extend_from_slice(&compress_to_vec(bytes, 6));
        v.extend_from_slice(&crc32fast::hash(bytes).to_le_bytes());
        v.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        v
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
