pub const FENCE: u32 = 1;
const OK: u32 = 0x1100;

pub fn completed(id: u64, reply: [u32; 6]) -> bool {
    let [response, flags, lo, hi, context, _] = reply;
    response == OK && flags == FENCE && context == 0 && id == (u64::from(hi) << 32 | u64::from(lo))
}

pub fn backing(address: usize, pixels: usize, width: usize, height: usize) -> Option<(u32, u32)> {
    if !(1..=1920).contains(&width)
        || !(1..=1080).contains(&height)
        || address == 0
        || !address.is_multiple_of(4)
        || width * height > pixels
    {
        return None;
    }
    let bytes = u32::try_from(width * height * 4).ok()?;
    let base = u32::try_from(address).ok()?;
    base.checked_add(bytes - 1)?;
    Some((base, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_matching_fence_releases_the_frame() {
        let reply = [OK, FENCE, 0x1234, 0x9abc, 0, 0];
        let id = (0x9abc_u64 << 32) + 0x1234;
        assert!(completed(id, reply));
        assert!(!completed(id - 1, reply));
        for index in 0..5 {
            let mut other = reply;
            other[index] ^= 1;
            assert!(!completed(id, other));
        }
    }

    #[test]
    fn backing_never_includes_padding_or_an_adjacent_allocated_page() {
        assert_eq!(backing(4096, 1024, 16, 16), Some((4096, 1024)));
        assert_eq!(
            backing(0xffff_f000, 1024, 32, 32),
            Some((0xffff_f000, 4096))
        );
        assert_eq!(backing(0xffff_f000, 2048, 32, 33), None);
        for (start, width, height) in [
            (0, 1, 1),
            (3, 1, 1),
            (4096, 0, 1),
            (4096, 1, 0),
            (4096, 1921, 1),
            (4096, 1, 1081),
            (usize::MAX, 1, 1),
        ] {
            assert_eq!(backing(start, usize::MAX, width, height), None);
        }
        assert_eq!(backing(8192, 1280 * 800 - 1, 1280, 800), None);
    }
}
