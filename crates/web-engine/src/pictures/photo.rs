use super::{Bitmap, Picture};
use lumen_page_wire::photo::palette;

fn opaque(bitmap: &Bitmap) -> bool {
    let channels = bitmap.channels;
    channels == 1
        || channels == 3
        || bitmap
            .samples
            .chunks_exact(channels)
            .all(|p| p[channels - 1] == 255)
}

fn rgb565([r, g, b]: [u8; 3]) -> u16 {
    let red = (u16::from(r) * 31 + 127) / 255;
    let green = (u16::from(g) * 63 + 127) / 255;
    let blue = (u16::from(b) * 31 + 127) / 255;
    (red << 11) | (green << 5) | blue
}

fn flat_color(texels: [[u8; 3]; 16]) -> (u16, u16) {
    let mut total = [0u32; 3];
    for rgb in texels {
        for (sum, value) in total.iter_mut().zip(rgb) {
            *sum += u32::from(value);
        }
    }
    let mut a = 0;
    let mut b = 0;
    for (sum, levels, shift) in [(total[0], 31, 11), (total[1], 63, 5), (total[2], 31, 0)] {
        let thirds = ((sum * levels * 3 + 2040) / 4080) as u16;
        let primary = (thirds + 1) / 3;
        a |= primary << shift;
        b |= (thirds - primary * 2) << shift;
    }
    (a, b)
}

fn block(texels: [[u8; 3]; 16], output: &mut [u8]) {
    let mut low = (u16::MAX, [0; 3]);
    let mut high = (0, [0; 3]);
    for rgb in texels {
        let [r, g, b] = rgb.map(u16::from);
        let light = 3 * r + 6 * g + b;
        if light < low.0 {
            low = (light, rgb);
        }
        if light >= high.0 {
            high = (light, rgb);
        }
    }
    let a = rgb565(low.1);
    let b = rgb565(high.1);
    if a == b {
        let (primary, secondary) = flat_color(texels);
        output[..2].copy_from_slice(&primary.max(secondary).to_le_bytes());
        output[2..4].copy_from_slice(&primary.min(secondary).to_le_bytes());
        output[4..].fill(if primary >= secondary { 0xaa } else { 0xff });
        return;
    }
    let (a, b) = (a.max(b), a.min(b));
    output[..2].copy_from_slice(&a.to_le_bytes());
    output[2..4].copy_from_slice(&b.to_le_bytes());
    let colors = palette(a, b).map(|p| p.to_be_bytes());
    let mut indices = 0u32;
    for (i, [r, g, b]) in texels.into_iter().enumerate() {
        let mut best = i32::MAX;
        let mut index = 0;
        for (n, [_, cr, cg, cb]) in colors.iter().copied().enumerate() {
            let dr = i32::from(cr) - i32::from(r);
            let dg = i32::from(cg) - i32::from(g);
            let db = i32::from(cb) - i32::from(b);
            let difference = 2 * dr * dr + 3 * dg * dg + db * db;
            if difference < best {
                best = difference;
                index = n as u32;
            }
        }
        indices |= index << (i * 2);
    }
    output[4..].copy_from_slice(&indices.to_le_bytes());
}

#[derive(Clone, Copy, Default)]
struct Footprint {
    positions: [u16; 4],
    weights: [u16; 4],
    count: usize,
}

impl Footprint {
    fn new(index: usize, source: usize, length: usize) -> Self {
        let start = index * source;
        let end = start + source;
        let first = start / length;
        let count = end.div_ceil(length) - first;
        let mut result = Self::default();
        if count > 4 {
            result.count = 4;
            result.weights = [64; 4];
            for i in 0..4 {
                result.positions[i] = ((8 * start + source * (2 * i + 1)) / (8 * length)) as u16;
            }
        } else {
            result.count = count;
            let mut covered = 0;
            for i in 0..count {
                let x = first + i;
                let extent = end.min((x + 1) * length) - start;
                let upto = (extent * 256 + source / 2) / source;
                result.positions[i] = x as u16;
                result.weights[i] = (upto - covered) as u16;
                covered = upto;
            }
        }
        result
    }
}

fn sample(bitmap: &Bitmap, x: &Footprint, y: &Footprint) -> [u8; 3] {
    let mut sums = [0u32; 3];
    for j in 0..y.count {
        let row = usize::from(y.positions[j]);
        let wy = u32::from(y.weights[j]);
        for i in 0..x.count {
            let weight = wy * u32::from(x.weights[i]);
            let rgb = bitmap.pixel(usize::from(x.positions[i]), row);
            for channel in 0..3 {
                sums[channel] += u32::from(rgb[channel]) * weight;
            }
        }
    }
    sums.map(|v| ((v + 32768) >> 16) as u8)
}

pub(super) fn compress(bitmap: &Bitmap, target: &mut Picture) -> bool {
    let room = target.pixels.len();
    if room < 32 * 1024 || bitmap.width.min(bitmap.height) < 64 || !opaque(bitmap) {
        return false;
    }
    let ratio = libm::sqrtf((room * 2) as f32 / (bitmap.width * bitmap.height) as f32)
        .min(super::MAX_EDGE as f32 / bitmap.width.max(bitmap.height) as f32)
        .min(1.0);
    let width = (bitmap.width as f32 * ratio) as usize & !3;
    let height = (bitmap.height as f32 * ratio) as usize & !3;
    let encoded = width * height / 2;
    if width == 0 || height == 0 || encoded > room {
        return false;
    }
    target.width = width as u16;
    target.height = height as u16;
    target.pixels.truncate(encoded);
    target.compressed = true;
    let mut blocks = target.pixels.chunks_exact_mut(8);
    for y in (0..height).step_by(4) {
        let rows: [_; 4] = core::array::from_fn(|i| Footprint::new(y + i, bitmap.height, height));
        for x in (0..width).step_by(4) {
            let cols: [_; 4] = core::array::from_fn(|i| Footprint::new(x + i, bitmap.width, width));
            let texels = core::array::from_fn(|i| sample(bitmap, &cols[i % 4], &rows[i / 4]));
            block(texels, blocks.next().unwrap());
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_page_wire::{Photo, MAX_RASTER_BYTES};

    #[test]
    fn solid_colors_use_the_interpolated_palette_without_a_larger_frame() {
        for value in 0u8..=255 {
            let rgb = [value, 255 - value, value.wrapping_mul(71)];
            let mut output = [0; 8];
            block([rgb; 16], &mut output);
            let image = Photo::new([4, 4], [0, 0, 4, 4], 0, &output).unwrap();
            let mut row = [0; 4];
            for index in 0..4 {
                image.row(index, &mut row).unwrap();
                for pixel in row {
                    let [_, r, g, b] = pixel.to_be_bytes();
                    assert!(r.abs_diff(rgb[0]) <= 2);
                    assert!(g.abs_diff(rgb[1]) <= 1);
                    assert!(b.abs_diff(rgb[2]) <= 2);
                }
            }
        }
    }

    #[test]
    fn sample_weights_cover_the_interval_with_bounded_work() {
        for (src, dst) in [(7, 4), (63, 24), (2048, 36), (1584, 956), (208, 208)] {
            for i in 0..dst {
                let area = Footprint::new(i, src, dst);
                assert!((1..=4).contains(&area.count));
                assert_eq!(area.weights.iter().sum::<u16>(), 256);
                for &p in &area.positions[..area.count] {
                    let x = usize::from(p);
                    assert!(x < src && (x + 1) * dst > i * src && x * dst < (i + 1) * src);
                }
            }
        }
    }

    #[test]
    fn fractional_downscaling_splits_edge_pixels_between_neighbors() {
        let map = Bitmap {
            width: 3,
            height: 2,
            channels: 3,
            samples: [255, 0, 0, 0, 255, 0, 0, 0, 255].repeat(2),
        };
        let row = Footprint::new(0, 2, 1);
        assert_eq!(sample(&map, &Footprint::new(0, 3, 2), &row), [170, 85, 0]);
        assert_eq!(sample(&map, &Footprint::new(1, 3, 2), &row), [0, 85, 170]);
    }

    #[test]
    fn opaque_stills_keep_detail_inside_the_same_storage() {
        let mut bitmap = Bitmap {
            width: 1584,
            height: 672,
            channels: 4,
            samples: [79, 156, 222, 255].repeat(1584 * 672),
        };
        let mut target =
            Picture::scaled(bitmap.width, bitmap.height, MAX_RASTER_BYTES / 2).unwrap();
        let old_pixels = target.pixels.len() / 4;
        let pointer = target.pixels.as_ptr();
        bitmap.samples[3] = 128;
        assert!(!compress(&bitmap, &mut target));
        assert!(!target.compressed);
        bitmap.samples[3] = 255;
        assert!(compress(&bitmap, &mut target));
        assert!(target.compressed);
        assert_eq!(pointer, target.pixels.as_ptr());
        let (w, h) = (target.width, target.height);
        assert!(usize::from(w) * usize::from(h) > 7 * old_pixels);
        let photo = Photo::new([w, h], [0, 0, w, h], 0, &target.pixels).unwrap();
        let mut row = [0; 2048];
        photo.row(usize::from(h) - 1, &mut row).unwrap();
        for p in &row[..usize::from(w)] {
            let [_, r, g, b] = p.to_be_bytes();
            assert!(r.abs_diff(79) <= 4 && g.abs_diff(156) <= 2 && b.abs_diff(222) <= 4);
        }
    }
}
