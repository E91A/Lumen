use super::{
    gif, limited_bitmap, webp, Bitmap, Picture, Pictures, MAX_EDGE, MAX_IMAGE_FILE,
    MAX_JPEG_PIXELS, MAX_PIXELS, MAX_RASTER_BYTES,
};
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;
use zune_png::PngDecoder;

const PREVIEW_PIXELS: usize = 4 * 1024 * 1024;
const MAX_PNG_PIXELS: usize = 1024 * 1024;
const PHOTO_PIXELS: usize = 1536 * 1024;
const LOSSLESS_PIXELS: usize = 768 * 1024;

#[derive(Clone, Copy)]
enum Format {
    Png,
    Jpeg,
    LossyWebp,
    LosslessWebp,
}

impl Format {
    fn limits(self) -> (usize, usize, usize) {
        match self {
            Self::Jpeg => (MAX_JPEG_PIXELS, PHOTO_PIXELS, 16),
            Self::Png => (MAX_PIXELS, MAX_PNG_PIXELS, 20),
            Self::LossyWebp => (MAX_PIXELS, PREVIEW_PIXELS, 8),
            Self::LosslessWebp => (MAX_PIXELS, LOSSLESS_PIXELS, 16),
        }
    }
}

struct Preview {
    size: (usize, usize),
    reserve: usize,
}

enum Raster {
    Ready(Bitmap),
    Large(Preview),
}

fn prepare(
    size: (usize, usize),
    format: Format,
    expand: bool,
    decode: impl FnOnce(usize) -> Option<Bitmap>,
) -> Option<Raster> {
    let (width, height) = size;
    if !(1..=MAX_EDGE).contains(&width) || !(1..=MAX_EDGE).contains(&height) {
        return None;
    }
    let pixels = width * height;
    let (ordinary, maximum, bytes) = format.limits();
    if pixels > maximum {
        return None;
    }
    if pixels > ordinary && !expand {
        let reserve = pixels * bytes + 2 * 1024 * 1024;
        return Some(Raster::Large(Preview { size, reserve }));
    }
    let bitmap = decode(pixels)?;
    if (bitmap.width, bitmap.height) != size {
        return None;
    }
    Some(Raster::Ready(bitmap))
}

fn read(data: &[u8], expand: bool) -> Option<Raster> {
    if data.is_empty() || data.len() > MAX_IMAGE_FILE {
        return None;
    }
    if data.starts_with(b"GIF") {
        return gif::decode(data).map(Raster::Ready);
    }
    if data.starts_with(b"RIFF") {
        let (size, lossy) = webp::inspect(data)?;
        let format = if lossy {
            Format::LossyWebp
        } else {
            Format::LosslessWebp
        };
        return prepare(size, format, expand, |pixels| {
            webp::read(data, size, lossy && pixels > MAX_PIXELS)
        });
    }
    let png_pixels = if expand { MAX_PNG_PIXELS } else { MAX_PIXELS };
    let options = DecoderOptions::new_safe()
        .set_use_unsafe(false)
        .set_strict_mode(true)
        .set_max_width(MAX_EDGE)
        .set_max_height(MAX_EDGE)
        .inflate_set_limit(8 * png_pixels + MAX_EDGE * 8)
        .png_set_confirm_crc(true)
        .png_set_strip_to_8bit(true)
        .png_set_decode_animated(false)
        .jpeg_set_max_scans(20)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let stream = ZCursor::new(data);
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut reader = PngDecoder::new_with_options(stream, options);
        reader.decode_headers().ok()?;
        let size = reader.dimensions()?;
        prepare(size, Format::Png, expand, |pixels| {
            let mut output = limited_bitmap(
                size,
                reader.output_buffer_size()?,
                reader.colorspace()?,
                pixels,
            )?;
            reader.decode_into(&mut output.samples).ok()?;
            Some(output)
        })
    } else if data.starts_with(b"\xff\xd8\xff") {
        let mut reader = JpegDecoder::new_with_options(stream, options);
        reader.decode_headers().ok()?;
        let size = reader.dimensions()?;
        prepare(size, Format::Jpeg, expand, |pixels| {
            let mut output = limited_bitmap(
                size,
                reader.output_buffer_size()?,
                reader.output_colorspace()?,
                pixels,
            )?;
            reader.decode_into(&mut output.samples).ok()?;
            Some(output)
        })
    } else {
        None
    }
}

#[cfg(test)]
fn temporary(_: usize, run: impl FnOnce() -> Option<()>) -> Option<()> {
    run()
}

#[cfg(not(test))]
use crate::runtime::temporary;

impl Pictures {
    fn preview_share(&self, count: usize, encoded: usize) -> usize {
        let share = self.allowance(count);
        if encoded > super::MAX_INPUT && count > 1 {
            let reserve = ((count.min(12) - 1) * 16 + 48) * 1024;
            return self
                .remaining()
                .saturating_sub(reserve)
                .min(MAX_RASTER_BYTES / 2)
                .max(share.min(16 * 1024));
        }
        let reserve = (count.min(12) * 8 + 16) * 1024;
        self.remaining()
            .saturating_sub(reserve)
            .min(MAX_RASTER_BYTES / 2)
            .max(share)
    }

    pub(super) fn raster(&mut self, data: &[u8], count: usize) -> Option<u32> {
        match read(data, false)? {
            Raster::Ready(bitmap) => {
                let size = (bitmap.width, bitmap.height);
                self.retain(bitmap, size, count)
            }
            Raster::Large(preview) => {
                let (width, height) = preview.size;
                let next = self.preview_pixels.checked_add(width * height)?;
                if next > PREVIEW_PIXELS {
                    return None;
                }
                let share = self.preview_share(count, data.len());
                let mut picture = Picture::scaled(width, height, share)?;
                self.preview_pixels = next;
                temporary(preview.reserve, || {
                    let Raster::Ready(bitmap) = read(data, true)? else {
                        return None;
                    };
                    if (bitmap.width, bitmap.height) != preview.size {
                        return None;
                    }
                    bitmap.draw_into(&mut picture, 4);
                    Some(())
                })?;
                self.store(picture, preview.size)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use webpkit::{Dimensions, Encoder, Image, Metadata, PixelLayout};

    #[test]
    fn large_files_in_a_gallery_do_not_starve_later_images() {
        let mut images = Pictures::default();
        let first = images.preview_share(12, MAX_IMAGE_FILE);
        assert!(first >= 128 * 1024);
        for _ in 0..12 {
            let room = images.preview_share(12, MAX_IMAGE_FILE);
            assert!(room >= 16 * 1024);
            images.used += room;
        }
        assert!(images.remaining() >= 48 * 1024);
    }

    #[test]
    fn detailed_images_use_the_same_thumbnail_pool() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let mut seed = 127u32;
        let mut samples = alloc::vec![0u8; 256 * 208 * 4];
        for p in samples.chunks_exact_mut(4) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            p.copy_from_slice(&seed.to_le_bytes());
            p[3] = 255;
        }
        let src = Image::from_parts(
            Dimensions::new(256, 208).unwrap(),
            PixelLayout::Rgba8,
            samples,
            true,
            Metadata::default(),
        );
        let mut data = Encoder::lossless().encode(&src).unwrap();
        assert!(data.len() > super::super::MAX_INPUT);
        let mut images = Pictures::default();
        assert!(images
            .insert(STANDARD.encode(&data).as_bytes(), 2)
            .is_none());
        let code = images.binary(&data, 2).unwrap();
        assert_eq!(((code >> 11) & 2047, code & 2047), (255, 207));
        assert!(images.used <= MAX_RASTER_BYTES / 2);
        let used = images.used;
        assert_eq!(images.binary(&data, 8), Some(code));
        assert_eq!(images.used, used);
        data.resize(MAX_IMAGE_FILE + 1, 0);
        assert!(images.binary(&data, 2).is_none());
        assert_eq!(images.used, used);
    }

    #[test]
    fn large_stills_are_scaled_before_retention_with_original_dimensions() {
        let src = Image::from_parts(
            Dimensions::new(520, 400).unwrap(),
            PixelLayout::Rgba8,
            [0x21, 0x90, 0xe1, 0x80].repeat(520 * 400),
            true,
            Metadata::default(),
        );
        let data = Encoder::lossless().encode(&src).unwrap();
        let mut images = Pictures::default();
        let id = images.binary(&data, 4).unwrap();
        assert_eq!(((id >> 11) & 2047, id & 2047), (519, 399));
        assert_eq!(images.preview_pixels, 520 * 400);
        let picture = &images.decoded[0];
        assert!((picture.width as usize) * (picture.height as usize) < 520 * 400);
        assert!(picture
            .rgba
            .chunks_exact(4)
            .all(|p| p == [0x21, 0x90, 0xe1, 0x80]));
        assert!(images.used <= MAX_RASTER_BYTES / 2);
        assert_eq!(images.binary(&data, 4), Some(id));
        assert_eq!(images.preview_pixels, 520 * 400);
        images.preview_pixels = PREVIEW_PIXELS - 1;
        assert!(images.raw(&data, 1).is_none());
        assert_eq!(images.decoded.len(), 1);
    }

    #[test]
    fn preflight_rejects_excessive_or_unknown_dimensions_without_decoding() {
        for format in [
            Format::Png,
            Format::Jpeg,
            Format::LossyWebp,
            Format::LosslessWebp,
        ] {
            let (_, limit, _) = format.limits();
            for dimensions in [
                (MAX_EDGE + 1, 1),
                (1, MAX_EDGE + 1),
                (0, 256),
                (MAX_EDGE, 1 + limit / MAX_EDGE),
            ] {
                assert!(prepare(dimensions, format, false, |_| panic!()).is_none());
            }
            assert!(matches!(
                prepare((MAX_EDGE, limit / MAX_EDGE), format, false, |_| panic!()),
                Some(Raster::Large(_))
            ));
        }
    }
}
