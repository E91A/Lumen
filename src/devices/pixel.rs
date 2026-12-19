pub use lumen_boot_common::PixelFormat as Format;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_and_pixel_width_are_preserved() {
        for (f, w, red, blue) in [
            (Format::Bgrx, 4, 0xff0000, 0xff),
            (Format::Rgbx, 4, 0xff, 0xff0000),
            (Format::Bgr24, 3, 0xff0000, 0xff),
            (Format::Rgb24, 3, 0xff, 0xff0000),
            (Format::Rgb565, 2, 0xf800, 0x001f),
            (Format::Rgb555, 2, 0x7c00, 0x1f),
            (Format::Rgb332, 1, 0xe0, 0x03),
        ] {
            assert_eq!(f.bytes(), w);
            for x in 0..4 {
                for y in 0..4 {
                    assert_eq!(f.packed(0xff0000, x, y), red);
                    assert_eq!(f.packed(0x0000ff, x, y), blue);
                    assert_eq!(f.packed(0, x, y), 0);
                }
            }
        }
        assert!(Format::from_gop(3, [0; 4]).is_none());
        assert!(Format::from_gop(2, [1, 1, 1, 0]).is_none());
    }
}
