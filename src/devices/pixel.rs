#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bgrx,
    Rgbx,
    Bgr24,
    Rgb24,
    Rgb565,
    Rgb555,
    Rgb332,
}

impl Format {
    pub fn from_gop(code: u32, masks: [u32; 4]) -> Option<Self> {
        Some(match (code, masks) {
            (0, _) => Self::Rgbx,
            (1, _) => Self::Bgrx,
            (2, [0xe0, 0x1c, 3, 0]) => Self::Rgb332,
            (2, [0xf800, 0x07e0, 0x001f, 0]) => Self::Rgb565,
            (2, [0x7c00, 0x03e0, 0x001f, 0 | 0x8000]) => Self::Rgb555,
            (2, [0xff0000, 0x00ff00, 0xff, 0]) => Self::Bgr24,
            (2, [0xff, 0x00ff00, 0xff0000, 0]) => Self::Rgb24,
            (2, [0xff0000, 0x00ff00, 0xff, 0xff000000]) => Self::Bgrx,
            (2, [0xff, 0x00ff00, 0xff0000, 0xff000000]) => Self::Rgbx,
            _ => return None,
        })
    }

    pub const fn bytes(self) -> usize {
        match self {
            Self::Bgrx | Self::Rgbx => 4,
            Self::Bgr24 | Self::Rgb24 => 3,
            Self::Rgb565 | Self::Rgb555 => 2,
            Self::Rgb332 => 1,
        }
    }

    pub fn packed(self, pixel: u32, x: usize, y: usize) -> u32 {
        let r = (pixel >> 16) & 255;
        let g = (pixel >> 8) & 255;
        let b = pixel & 255;
        match self {
            Self::Bgrx | Self::Bgr24 => pixel & 0x00ff_ffff,
            Self::Rgbx | Self::Rgb24 => pixel.swap_bytes() >> 8,
            Self::Rgb565 => ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3),
            Self::Rgb555 => ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3),
            Self::Rgb332 => {
                let threshold =
                    [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]][y & 3][x & 3];
                let level = |n: u32, steps: u32| (n * steps + threshold * 16) / 255;
                (level(r, 7) << 5) | (level(g, 7) << 2) | level(b, 3)
            }
        }
    }
}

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
