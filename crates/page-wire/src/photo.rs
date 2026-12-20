use super::MAX_RASTER_BYTES;

pub const IMAGE_EDGE: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Photo<'a> {
    pub(super) size: [u16; 2],
    pub(super) crop: [u16; 4],
    pub(super) invert: u8,
    pub(super) blocks: &'a [u8],
}

pub(super) fn encoded_size([width, height]: [u16; 2]) -> Option<usize> {
    let (w, h) = (usize::from(width), usize::from(height));
    if !(1..=IMAGE_EDGE).contains(&w) || !(1..=IMAGE_EDGE).contains(&h) {
        return None;
    }
    let bytes = w.div_ceil(4) * h.div_ceil(4) * 8;
    (bytes <= MAX_RASTER_BYTES).then_some(bytes)
}

fn expand(value: u16) -> [u8; 3] {
    let r = (value >> 11) as u8;
    let g = ((value >> 5) & 63) as u8;
    let b = (value & 31) as u8;
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

#[inline]
pub fn palette(first: u16, second: u16) -> [u32; 4] {
    let a = expand(first);
    let b = expand(second);
    let mix = |weight: u16| {
        let channel =
            |i: usize| ((u16::from(a[i]) * weight + u16::from(b[i]) * (3 - weight) + 1) / 3) as u8;
        u32::from_be_bytes([0, channel(0), channel(1), channel(2)])
    };
    [
        u32::from_be_bytes([0, a[0], a[1], a[2]]),
        u32::from_be_bytes([0, b[0], b[1], b[2]]),
        mix(2),
        mix(1),
    ]
}

impl<'a> Photo<'a> {
    pub fn new(size: [u16; 2], crop: [u16; 4], invert: u8, blocks: &'a [u8]) -> Option<Self> {
        let [left, top, right, bottom] = crop;
        if left >= right
            || top >= bottom
            || right > size[0]
            || bottom > size[1]
            || blocks.len() != encoded_size(size)?
        {
            return None;
        }
        Some(Self {
            size,
            crop,
            invert,
            blocks,
        })
    }

    pub fn dimensions(self) -> [usize; 2] {
        [
            usize::from(self.crop[2] - self.crop[0]),
            usize::from(self.crop[3] - self.crop[1]),
        ]
    }

    pub fn columns(mut self, range: core::ops::Range<usize>) -> Option<Self> {
        if range.is_empty() || range.end > self.dimensions()[0] {
            return None;
        }
        let left = self.crop[0];
        self.crop[0] = left + range.start as u16;
        self.crop[2] = left + range.end as u16;
        Some(self)
    }

    pub fn row(self, index: usize, output: &mut [u32]) -> Option<()> {
        let [width, height] = self.dimensions();
        if index >= height || output.len() < width {
            return None;
        }
        let y = usize::from(self.crop[1]) + index;
        let left = usize::from(self.crop[0]);
        let right = left + width;
        let stride = usize::from(self.size[0]).div_ceil(4);
        let mut start = (y / 4 * stride + left / 4) * 8;
        for x in ((left & !3)..right).step_by(4) {
            let block = &self.blocks[start..start + 8];
            let colors = palette(
                u16::from_le_bytes([block[0], block[1]]),
                u16::from_le_bytes([block[2], block[3]]),
            );
            let indices = usize::from(block[4 + y % 4]);
            let texels = [
                colors[indices & 3],
                colors[(indices >> 2) & 3],
                colors[(indices >> 4) & 3],
                colors[indices >> 6],
            ];
            if x >= left && x + 4 <= right {
                output[x - left..x - left + 4].copy_from_slice(&texels);
            } else {
                let from = left.max(x);
                let to = right.min(x + 4);
                output[from - left..to - left].copy_from_slice(&texels[from - x..to - x]);
            }
            start += 8;
        }
        if self.invert != 0 {
            let amount = u16::from(self.invert);
            for color in &mut output[..width] {
                let mut bytes = color.to_be_bytes();
                for value in &mut bytes[1..] {
                    let c = u16::from(*value);
                    *value = ((c * (255 - amount) + (255 - c) * amount + 127) / 255) as u8;
                }
                *color = u32::from_be_bytes(bytes);
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_columns_stay_inside_the_original_crop_and_decode_identically() {
        let blocks = core::array::from_fn::<u8, 64, _>(|i| (89 * i + 37) as u8);
        for amount in [0, 100, 255] {
            let image = Photo::new([15, 7], [2, 1, 13, 7], amount, &blocks).unwrap();
            assert!(image.columns(0..0).is_none());
            assert!(image.columns(0..12).is_none());
            assert!(image.columns(3..usize::MAX).is_none());
            assert_eq!(
                image.columns(1..10).unwrap().columns(1..9),
                image.columns(2..10)
            );
            for y in 0..6 {
                let mut expected = [0; 11];
                image.row(y, &mut expected).unwrap();
                for start in 0..11 {
                    for end in start + 1..=11 {
                        let view = image.columns(start..end).unwrap();
                        let mut actual = [u32::MAX; 12];
                        view.row(y, &mut actual).unwrap();
                        assert_eq!(&actual[..end - start], &expected[start..end]);
                        assert_eq!(actual[end - start], u32::MAX);
                    }
                }
            }
        }
    }

    #[test]
    fn crop_crosses_edge_blocks_and_preserves_partial_rows() {
        let mut blocks = [0; 32];
        blocks[..8].copy_from_slice(&[0, 248, 31, 0, 0, 0, 0, 0xe4]);
        blocks[8..10].copy_from_slice(&[224, 7]);
        blocks[16..18].copy_from_slice(&[255, 255]);
        let mut row = [9; 5];
        let image = Photo::new([5, 6], [1, 3, 5, 5], 0, &blocks).unwrap();
        assert_eq!(image.dimensions(), [4, 2]);
        image.row(0, &mut row).unwrap();
        assert_eq!(row, [0x0000ff, 0xaa0055, 0x5500aa, 0x00ff00, 9]);
        image.row(1, &mut row).unwrap();
        assert_eq!(row, [0xffffff, 0xffffff, 0xffffff, 0, 9]);
        assert!(image.row(2, &mut row).is_none());
        assert!(image.row(0, &mut row[..3]).is_none());
        Photo::new([5, 6], [1, 3, 5, 5], 255, &blocks)
            .unwrap()
            .row(1, &mut row)
            .unwrap();
        assert_eq!(row, [0, 0, 0, 0xffffff, 9]);
        for bad in [[0, 0, 0, 1], [1, 1, 3, 1], [0, 0, 6, 6], [0, 0, 5, 7]] {
            assert!(Photo::new([5, 6], bad, 0, &blocks).is_none());
        }
        assert!(Photo::new([5, 6], [0, 0, 5, 6], 0, &blocks[..31]).is_none());
        assert!(encoded_size([2048, 2048]).is_none());
        assert!(encoded_size([2049, 1]).is_none());
    }
}
