mod gif;
mod raster;
mod scale;
mod webp;

use alloc::vec::Vec;
use base64::{engine::general_purpose::STANDARD, Engine};
use lumen_page_wire::{Bounds, Builder, MAX_IMAGE_FILE, MAX_RASTER_BYTES};
use sha2::{Digest, Sha256};
use zune_core::colorspace::ColorSpace;

const MAX_ENTRIES: usize = 24;
const MAX_INPUT: usize = 120 * 1024;
const MAX_EDGE: usize = 2048;
const MAX_PIXELS: usize = 192 * 1024;
const MAX_JPEG_PIXELS: usize = 512 * 1024;

#[derive(Default)]
pub struct Pictures {
    decoded: Vec<Picture>,
    binaries: Vec<([u8; 32], u32)>,
    used: usize,
    preview_pixels: usize,
    image_room: usize,
    thumbnail: usize,
}

struct Picture {
    labels: Vec<crate::vector::Label>,
    width: u16,
    height: u16,
    rgba: Vec<u8>,
}

struct Bitmap {
    width: usize,
    height: usize,
    channels: usize,
    samples: Vec<u8>,
}

fn buffer(dim: (usize, usize), size: usize, space: ColorSpace) -> Option<Bitmap> {
    limited_bitmap(dim, size, space, MAX_PIXELS)
}

fn limited_bitmap(
    dim: (usize, usize),
    size: usize,
    space: ColorSpace,
    max_pixels: usize,
) -> Option<Bitmap> {
    let (width, height) = dim;
    let channels = match space {
        ColorSpace::Luma => 1,
        ColorSpace::LumaA => 2,
        ColorSpace::RGB => 3,
        ColorSpace::RGBA => 4,
        _ => return None,
    };
    if !(1..=MAX_EDGE).contains(&width)
        || !(1..=MAX_EDGE).contains(&height)
        || width * height > max_pixels
        || size != width * height * channels
    {
        return None;
    }
    let mut samples = Vec::new();
    samples.try_reserve_exact(size).ok()?;
    samples.resize(size, 0);
    Some(Bitmap {
        width,
        height,
        channels,
        samples,
    })
}

fn alpha_mask(pixels: &mut [u8], color: u32) {
    let [a, r, g, b] = color.to_be_bytes();
    for pixel in pixels.chunks_exact_mut(4) {
        let opacity = (u16::from(pixel[3]) * u16::from(a) + 127) / 255;
        pixel.copy_from_slice(&[r, g, b, opacity as u8]);
    }
}

fn invert_pixels(pixels: &mut [u8], amount: u8) {
    if amount == 0 {
        return;
    }
    for p in pixels.chunks_exact_mut(4) {
        if amount == 255 {
            for c in &mut p[..3] {
                *c = !*c;
            }
        } else {
            let weight = u16::from(amount);
            for c in &mut p[..3] {
                let v = u16::from(*c);
                *c = ((v * (255 - weight) + (255 - v) * weight + 127) / 255) as u8;
            }
        }
    }
}

impl Bitmap {
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let start = (y * self.width + x) * self.channels;
        let p = &self.samples[start..];
        match self.channels {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        }
    }

    fn draw_into(&self, target: &mut Picture, samples: usize) {
        scale::reduce(
            [self.width, self.height],
            [target.width as usize, target.height as usize],
            |x, y| self.pixel(x, y),
            &mut target.rgba,
            samples,
        );
    }

    fn fit(self, budget: usize) -> Option<Picture> {
        let pixels = self.width * self.height;
        if self.channels == 4 && pixels <= (budget / 4).min(MAX_RASTER_BYTES / 8) {
            return Some(Picture {
                labels: Vec::new(),
                width: self.width as u16,
                height: self.height as u16,
                rgba: self.samples,
            });
        }
        let mut target = Picture::scaled(self.width, self.height, budget)?;
        self.draw_into(&mut target, MAX_EDGE);
        Some(target)
    }
}

impl Picture {
    fn dimensions(w: usize, h: usize, budget: usize) -> Option<[usize; 2]> {
        if w == 0 || h == 0 {
            return None;
        }
        let limit = (budget / 4).min(MAX_RASTER_BYTES / 8);
        let pixels = w * h;
        if pixels <= limit {
            return Some([w, h]);
        }
        if limit < 1024 {
            return None;
        }
        let scale = libm::sqrtf(limit as f32 / pixels as f32).min(1.0);
        let width = (w as f32 * scale).max(1.0) as usize;
        let height = (h as f32 * scale).max(1.0) as usize;
        (width * height <= limit).then_some([width, height])
    }

    fn scaled(w: usize, h: usize, budget: usize) -> Option<Self> {
        let [width, height] = Self::dimensions(w, h, budget)?;
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(width * height * 4).ok()?;
        rgba.resize(width * height * 4, 0);
        Some(Self {
            labels: Vec::new(),
            width: width as u16,
            height: height as u16,
            rgba,
        })
    }
}

impl Pictures {
    pub fn image_room(&mut self, batch: usize) -> usize {
        if batch == 0 {
            self.image_room = 0;
            self.thumbnail = 0;
        } else if (8..=12).contains(&batch) && self.image_room == 0 {
            let keep = (batch * 4 + 16) * 1024;
            let spare = (MAX_RASTER_BYTES - self.used).saturating_sub(keep);
            self.image_room = spare.min(64 * 1024);
            if self.image_room > 0 {
                self.thumbnail = (self.remaining() - 16 * 1024) / batch;
            }
        }
        self.image_room
    }

    fn remaining(&self) -> usize {
        MAX_RASTER_BYTES - self.used - self.image_room
    }

    pub fn insert(&mut self, encoded: &[u8], count: usize) -> Option<u32> {
        if self.decoded.len() >= MAX_ENTRIES
            || encoded.len() > MAX_INPUT.div_ceil(3) * 4
            || self.remaining() == 0
        {
            return None;
        }
        let data = STANDARD.decode(encoded).ok()?;
        if data.len() > MAX_INPUT {
            return None;
        }
        self.raw(&data, count)
    }

    pub fn binary(&mut self, data: &[u8], count: usize) -> Option<u32> {
        if data.is_empty() || data.len() > MAX_IMAGE_FILE {
            return None;
        }
        let key: [u8; 32] = Sha256::digest(data).into();
        if let Some((_, id)) = self.binaries.iter().find(|(digest, _)| *digest == key) {
            return Some(*id);
        }
        if count == 0 {
            return None;
        }
        let id = self.raw(data, count)?;
        self.binaries.push((key, id));
        Some(id)
    }

    fn raw(&mut self, data: &[u8], count: usize) -> Option<u32> {
        if self.decoded.len() >= MAX_ENTRIES || data.len() > MAX_IMAGE_FILE || self.remaining() == 0
        {
            return None;
        }
        if data.starts_with(b"\x89PNG")
            || data.starts_with(b"\xff\xd8")
            || data.starts_with(b"RIFF")
            || data.starts_with(b"GIF")
        {
            self.raster(data, count)
        } else {
            self.vector(data, count)
        }
    }

    pub fn vector(&mut self, data: &[u8], count: usize) -> Option<u32> {
        if self.decoded.len() >= MAX_ENTRIES || data.len() > MAX_INPUT || self.remaining() == 0 {
            return None;
        }
        let crate::vector::Raster {
            natural,
            mut pixels,
            labels,
        } = crate::vector::rasterize(core::str::from_utf8(data).ok()?, self.allowance(count) / 4)?;
        let (w, h) = (pixels.width() as usize, pixels.height() as usize);

        for p in pixels.data_mut().chunks_exact_mut(4) {
            let a = u16::from(p[3]);
            if a != 255 && a != 0 {
                for channel in &mut p[..3] {
                    *channel = ((u16::from(*channel) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        let bitmap = Bitmap {
            width: w,
            height: h,
            channels: 4,
            samples: pixels.take(),
        };
        let id = self.retain(bitmap, natural, count)?;
        self.decoded.last_mut()?.labels = labels;
        Some(id)
    }

    pub fn labels(&self, index: u8) -> &[crate::vector::Label] {
        self.decoded
            .get(usize::from(index).wrapping_sub(1))
            .map_or(&[], |p| p.labels.as_slice())
    }

    fn allowance(&self, count: usize) -> usize {
        let share = if count <= 1 {
            MAX_RASTER_BYTES
        } else {
            (MAX_RASTER_BYTES - 48 * 1024) / count.min(12)
        };
        let share = if self.thumbnail == 0 {
            share
        } else {
            share.min(self.thumbnail)
        };
        share.min(self.remaining())
    }

    fn retain(
        &mut self,
        bitmap: Bitmap,
        (width, height): (usize, usize),
        count: usize,
    ) -> Option<u32> {
        let picture = bitmap.fit(self.allowance(count))?;
        self.store(picture, (width, height))
    }

    fn store(&mut self, picture: Picture, (width, height): (usize, usize)) -> Option<u32> {
        if picture.rgba.len() > self.remaining() || self.decoded.len() >= MAX_ENTRIES {
            return None;
        }
        let dimensions = (((width - 1) as u32) << 11) | (height - 1) as u32;
        self.used += picture.rgba.len();
        self.decoded.push(picture);
        Some((self.decoded.len() as u32) << 22 | dimensions)
    }

    pub fn crop(
        &self,
        index: u8,
        image: Bounds,
        clip: Bounds,
        invert: u8,
        mask: Option<u32>,
        out: &mut Builder,
    ) -> Option<bool> {
        let Some(p) = self.decoded.get(usize::from(index).wrapping_sub(1)) else {
            return Some(false);
        };
        if image.w <= 0 || image.h <= 0 {
            return Some(false);
        }
        let x = image.x.max(clip.x);
        let y = image.y.max(clip.y);
        let w = (image.x + image.w).min(clip.x + clip.w) - x;
        let h = (image.y + image.h).min(clip.y + clip.h) - y;
        if w <= 0 || h <= 0 {
            return Some(true);
        }
        if !(-8192..=8192).contains(&x) || !(-8192..=119800).contains(&y) {
            return Some(false);
        }
        let area = Bounds { x, y, w, h };

        fn cut(start: i32, len: i32, full: i32, source: u16) -> (usize, usize) {
            let ratio = |n: i32| (n * i32::from(source) + full / 2) / full;
            let a = ratio(start).min(i32::from(source) - 1);
            let b = ratio(start + len).max(a + 1).min(i32::from(source));
            (a as usize, b as usize)
        }

        let (x0, x1) = cut(x - image.x, w, image.w, p.width);
        let (y0, y1) = cut(y - image.y, h, image.h, p.height);
        let source_size = [x1 - x0, y1 - y0];
        let Some([width, height]) = Picture::dimensions(
            source_size[0].min(w as usize),
            source_size[1].min(h as usize),
            out.raster_remaining(),
        ) else {
            out.mark_partial();
            return Some(false);
        };
        if !out.raster_fits(area, width * height * 4) {
            out.mark_partial();
            return Some(false);
        }
        let stride = usize::from(p.width) * 4;
        let source = p.rgba.get(y0 * stride + x0 * 4..)?;
        let pixels = if source_size == [width, height] {
            out.raster_from(area, width as u16, height as u16, source, stride)?
        } else {
            let target = out.raster_mut(area, width as u16, height as u16)?;
            scale::reduce(
                source_size,
                [width, height],
                |x, y| {
                    let i = y * stride + x * 4;
                    [source[i], source[i + 1], source[i + 2], source[i + 3]]
                },
                target,
                8,
            );
            target
        };
        if let Some(color) = mask {
            alpha_mask(pixels, color);
        }
        invert_pixels(pixels, invert);
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_image_can_use_the_remaining_frame_space() {
        let mut images = Pictures::default();
        let size = (256, 192);
        let mut source = buffer(size, 256 * 192 * 4, ColorSpace::RGBA).unwrap();
        source.samples.fill(88);
        images.retain(source, size, 1).unwrap();
        let mut out = Builder::new(884, 900, 0, false, "").unwrap();
        let area = Bounds {
            x: 0,
            y: 0,
            w: 640,
            h: 480,
        };
        out.raster_mut(area, 320, 216).unwrap();
        assert_eq!(images.crop(1, area, area, 0, None, &mut out), Some(true));
        let frame = out.frame().unwrap();
        assert!(!frame.partial);
        let Some(lumen_page_wire::Item::Raster {
            area: drawn,
            width,
            height,
            rgba,
        }) = frame.items().last()
        else {
            panic!("missing image")
        };
        assert_eq!(drawn, area);
        assert!(width < 256 && height < 192 && width > 160 && height > 120);
        assert!(rgba.iter().all(|v| *v == 88));
        assert!(images.used <= MAX_RASTER_BYTES);
    }

    #[test]
    fn invert_interpolates_rgb_without_changing_alpha() {
        let mut pixels = [0, 100, 255, 190, 218, 1, 0, 127];
        invert_pixels(&mut pixels, 255);
        assert_eq!(pixels, [255, 155, 0, 190, 37, 254, 255, 127]);
        invert_pixels(&mut pixels, 128);
        assert_eq!(pixels, [127, 127, 128, 190, 128, 127, 127, 127]);
    }

    pub(crate) const PNG:&[u8]=b"iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAYAAACddGYaAAAAE0lEQVR42mMUSrvcwQAFTAxIAAAqRQHXteUNYQAAAABJRU5ErkJggg==";
    const GRAY:&[u8]=b"iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAAAAAC4HznGAAAAEElEQVR42mOMZmBgYmBgAAAClQBfDqi5nAAAAABJRU5ErkJggg==";
    const JPEG:&[u8]=b"/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAACAAMDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAX/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAABAb/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCMAGv3/9k=";

    #[test]
    fn larger_photos_are_reduced_before_retention() {
        let dim = (700, 658);
        let bytes = dim.0 * dim.1 * 3;
        assert!(buffer(dim, bytes, ColorSpace::RGB).is_none());
        let src = limited_bitmap(dim, bytes, ColorSpace::RGB, MAX_JPEG_PIXELS).unwrap();
        let mut images = Pictures::default();
        images.retain(src, dim, 4).unwrap();
        assert!(images.used <= MAX_RASTER_BYTES / 4);
        assert!(limited_bitmap(
            (1024, 513),
            1024 * 513 * 3,
            ColorSpace::RGB,
            MAX_JPEG_PIXELS
        )
        .is_none());
    }

    #[test]
    fn repeated_small_icons_fit_their_visible_area_in_the_frame() {
        let mut images = Pictures::default();
        let mut icon = buffer((128, 128), 128 * 128 * 4, ColorSpace::RGBA).unwrap();
        icon.samples.fill(233);
        images.retain(icon, (128, 128), 1).unwrap();
        let mut out = Builder::new(800, 600, 0, false, "Icons").unwrap();
        for x in 0..20 {
            let r = Bounds {
                x: x * 30,
                y: 0,
                w: 24,
                h: 24,
            };
            assert_eq!(images.crop(1, r, r, 0, None, &mut out), Some(true));
        }
        assert_eq!(out.raster_remaining(), MAX_RASTER_BYTES - 20 * 24 * 24 * 4);
        let bytes = out.finish().unwrap();
        let frame = lumen_page_wire::Frame::parse(&bytes).unwrap();
        assert_eq!(frame.items().count(), 20);
        for item in frame.items() {
            let lumen_page_wire::Item::Raster {
                width,
                height,
                rgba,
                ..
            } = item
            else {
                panic!("missing icon")
            };
            assert_eq!((width, height), (24, 24));
            assert!(rgba.iter().all(|v| *v == 233));
        }
    }

    #[test]
    fn image_bursts_can_borrow_only_unoccupied_raster_space() {
        let mut images = Pictures::default();
        assert_eq!(images.image_room(7), 0);
        let logo = buffer((128, 128), 128 * 128 * 4, ColorSpace::RGBA).unwrap();
        images.retain(logo, (128, 128), 1).unwrap();
        let extra = images.image_room(12);
        assert_eq!(extra, 64 * 1024);
        for _ in 0..12 {
            let rgba = buffer((240, 180), 240 * 180 * 4, ColorSpace::RGBA).unwrap();
            images.retain(rgba, (240, 180), 12).unwrap();
            assert_eq!(images.image_room(12), extra);
        }
        assert!(images.remaining() >= 16 * 1024);
        assert!(images.used + extra <= MAX_RASTER_BYTES);
        let before = images.remaining();
        assert_eq!(images.image_room(0), 0);
        assert_eq!(images.remaining(), before + extra);
        let mut full = Pictures {
            used: MAX_RASTER_BYTES - 32 * 1024,
            ..Pictures::default()
        };
        assert_eq!(full.image_room(12), 0);
        assert_eq!(full.remaining(), 32 * 1024);
    }

    #[test]
    fn identical_binary_images_reuse_their_id_even_when_full() {
        let mut images = Pictures::default();
        let data = STANDARD.decode(PNG).unwrap();
        let another = STANDARD.decode(GRAY).unwrap();
        assert_eq!(images.binary(&data, 0), None);
        let id = images.binary(&data, 4).unwrap();
        assert_eq!(images.binary(&another, 0), None);
        assert_eq!(images.binary(&data, 0), Some(id));
        assert_eq!(images.binary(&data, 12), Some(id));
        assert_eq!(images.used, 24);
        assert_eq!(images.binaries.len(), 1);
        assert_eq!(images.decoded.len(), 1);
        assert_ne!(images.binary(&another, 2).unwrap(), id);
        for _ in images.decoded.len()..MAX_ENTRIES {
            images.insert(PNG, 4).unwrap();
        }
        assert_eq!(images.binary(&data, 0), Some(id));
        assert_eq!(images.binary(&data, 1), Some(id));
        assert_eq!(images.binary(&STANDARD.decode(JPEG).unwrap(), 3), None);
        assert_eq!(images.binaries.len(), 2);
    }

    #[test]
    fn raw_and_embedded_images_use_the_same_budget_and_decoder() {
        let mut images = Pictures::default();
        let data = STANDARD.decode(PNG).unwrap();
        let a = images.raw(&data, 1).unwrap();
        let b = images.insert(PNG, 1).unwrap();
        assert_eq!(a & 0x3fffff, b & 0x3fffff);
        assert!(images.raw(&alloc::vec![0;MAX_INPUT+1], 1).is_none());
        assert!(images.raw(&data[..8], 1).is_none());
    }

    #[test]
    fn png_alpha_grayscale_and_jpeg_use_bounded_rgba() {
        let mut images = Pictures::default();
        for (i, s) in [PNG, GRAY, JPEG].into_iter().enumerate() {
            let code = images.insert(s, 1).unwrap();
            assert_eq!(code, ((i as u32 + 1) << 22) | (2 << 11) | 1);
            assert_eq!(images.decoded[i].rgba.len(), 24);
        }
        assert_eq!(&images.decoded[0].rgba[..4], &[18, 102, 211, 136]);
        assert_eq!(&images.decoded[1].rgba[..4], &[91, 91, 91, 255]);
        let jpeg = &images.decoded[2].rgba[..4];
        for (a, b) in jpeg.iter().zip([202, 57, 79, 255]) {
            assert!(a.abs_diff(b) <= 3, "{jpeg:?}");
        }
    }

    #[test]
    fn rejects_bad_encodings_dimensions_and_frame_excess() {
        let mut pictures = Pictures::default();
        for invalid in [
            b"not base64".as_slice(),
            b"YWJjZA==",
            &PNG[..48],
            &JPEG[..44],
        ] {
            assert!(pictures.insert(invalid, 1).is_none());
        }
        assert!(buffer((2048, 2048), 16 * 1024 * 1024, ColorSpace::RGBA).is_none());
        assert!(buffer((1, 1), 2, ColorSpace::RGBA).is_none());
        for _ in 0..MAX_ENTRIES {
            assert!(pictures.insert(PNG, 1).is_some());
        }
        assert!(pictures.insert(PNG, 1).is_none());
        assert_eq!(pictures.used, 24 * MAX_ENTRIES);
    }

    #[test]
    fn large_vectors_share_room_with_small_rasters() {
        let mut images = Pictures::default();
        let data =
            br#"<svg width="640" height="360"><circle cx="90" cy="90" r="80" fill="blue"/></svg>"#;
        for i in 1..=6 {
            let code = images.vector(data, 6).unwrap();
            assert_eq!(code, (i << 22) | (639 << 11) | 359);
        }
        assert!(images.used <= MAX_RASTER_BYTES - 48 * 1024);
        for _ in 0..12 {
            images.insert(PNG, 18).unwrap();
        }
        assert_eq!(images.decoded.len(), 18);
    }

    #[test]
    fn multi_picture_pages_share_the_same_cache_and_keep_natural_dimensions() {
        let mut images = Pictures::default();
        for index in 1..=4 {
            let rgba = buffer((312, 200), 312 * 200 * 4, ColorSpace::RGBA).unwrap();
            let id = images.retain(rgba, (312, 200), 4).unwrap();
            assert_eq!(id, index << 22 | 311 << 11 | 199);
        }
        assert!(images.used <= MAX_RASTER_BYTES - 48 * 1024);
        assert!(images
            .decoded
            .iter()
            .all(|p| p.width > 160 && p.width < 312));
    }

    #[test]
    fn reduction_keeps_transparent_pixels_from_darkening_edges() {
        let mut src = buffer((512, 256), 512 * 256 * 4, ColorSpace::RGBA).unwrap();
        src.samples[0..4].copy_from_slice(&[244, 88, 40, 255]);
        let p = src.fit(MAX_RASTER_BYTES).unwrap();
        assert_eq!(&p.rgba[0..3], &[244, 88, 40]);
        assert!(p.rgba.len() <= MAX_RASTER_BYTES / 2);
    }
}
