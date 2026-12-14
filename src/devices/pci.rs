pub const VIRTIO_BYTES: usize = 0x4000;

pub fn virtio_aperture(low: u32, high: u32, physical_bits: u8) -> Option<usize> {
    if low & 15 != 12 || !(33..=52).contains(&physical_bits) {
        return None;
    }
    let base = (u64::from(high) << 32) | u64::from(low & !15);
    let limit = 1_u64 << physical_bits.min(40);
    let size = VIRTIO_BYTES as u64;
    if !base.is_multiple_of(size) || base < 1 << 32 || base.checked_add(size)? > limit {
        return None;
    }
    usize::try_from(base).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_bar_tracks_guest_physical_width() {
        assert_eq!(virtio_aperture(12, 8, 36), Some(32 << 30));
        assert_eq!(virtio_aperture(12, 128, 40), Some(512 << 30));
        assert_eq!(
            virtio_aperture(0xffff_c00c, 255, 48),
            Some((1 << 40) - VIRTIO_BYTES)
        );
        for (lo, hi, bits) in [
            (12, 0, 40),
            (12, 128, 36),
            (12, 256, 52),
            (0x100c, 8, 36),
            (13, 8, 36),
            (4, 8, 36),
            (12, u32::MAX, 52),
            (12, 8, 0),
            (12, 8, 255),
        ] {
            assert_eq!(virtio_aperture(lo, hi, bits), None);
        }
    }
}
