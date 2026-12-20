mod canvas;
mod frame;
mod gif;
mod photo;
mod raster;
mod scale;
mod webp;

use alloc::vec::Vec;
use base64::{engine::general_purpose::STANDARD, Engine};
pub use frame::FrameImages;
use lumen_page_wire::{MAX_IMAGE_FILE, MAX_RASTER_BYTES};
use sha2::{Digest, Sha256};
use zune_core::colorspace::ColorSpace;

const MAX_ENTRIES: usize = 24;
const ICON_SLOTS: usize = 8;
const ICON_EDGE: usize = 32;
const MAX_INPUT: usize = 120 * 1024;
const MAX_EDGE: usize = 2048;
const SOURCE_EDGE: usize = 4096;
const MAX_PIXELS: usize = 192 * 1024;
const MAX_JPEG_PIXELS: usize = 512 * 1024;

#[derive(Default)]
pub struct Pictures {
    decoded: Vec<Picture>,
    icons: usize,
    canvases: [u8; 8],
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
    pixels: Vec<u8>,
    compressed: bool,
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
    if !(1..=SOURCE_EDGE).contains(&width)
        || !(1..=SOURCE_EDGE).contains(&height)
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
            &mut target.pixels,
            samples,
        );
    }

    fn fit(self, budget: usize) -> Option<Picture> {
        let pixels = self.width * self.height;
        if self.channels == 4
            && self.width.max(self.height) <= MAX_EDGE
            && pixels <= (budget / 4).min(MAX_RASTER_BYTES / 8)
        {
            return Some(Picture {
                labels: Vec::new(),
                width: self.width as u16,
                height: self.height as u16,
                pixels: self.samples,
                compressed: false,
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
        if pixels <= limit && w.max(h) <= MAX_EDGE {
            return Some([w, h]);
        }
        if limit < 1024 {
            return None;
        }
        let scale = libm::sqrtf(limit as f32 / pixels as f32)
            .min(MAX_EDGE as f32 / w.max(h) as f32)
            .min(1.0);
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
            pixels: rgba,
            compressed: false,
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

    fn full(&self) -> bool {
        self.decoded.len() >= MAX_ENTRIES + self.icons
    }

    pub fn insert(&mut self, encoded: &[u8], count: usize) -> Option<u32> {
        if self.full() || encoded.len() > MAX_INPUT.div_ceil(3) * 4 || self.remaining() == 0 {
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
        if self.full() || data.len() > MAX_IMAGE_FILE || self.remaining() == 0 {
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
        let candidate = self.icons < ICON_SLOTS && data.len() <= 2048;
        if (self.full() && !candidate) || data.len() > MAX_INPUT || self.remaining() == 0 {
            return None;
        }
        let budget = self.allowance(count) / 4;
        let budget = if self.full() {
            budget.min(ICON_EDGE * ICON_EDGE)
        } else {
            budget
        };
        let crate::vector::Raster {
            natural,
            mut pixels,
            labels,
        } = crate::vector::rasterize(core::str::from_utf8(data).ok()?, budget)?;
        let icon = candidate && labels.is_empty() && natural.0.max(natural.1) <= ICON_EDGE;
        if self.full() && !icon {
            return None;
        }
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
        let mut picture = bitmap.fit(self.allowance(count))?;
        picture.labels = labels;
        self.store_picture(picture, natural, icon)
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

    fn store(&mut self, picture: Picture, natural: (usize, usize)) -> Option<u32> {
        self.store_picture(picture, natural, false)
    }

    fn store_picture(
        &mut self,
        picture: Picture,
        (width, height): (usize, usize),
        icon: bool,
    ) -> Option<u32> {
        if picture.pixels.len() > self.remaining()
            || !(1..=SOURCE_EDGE).contains(&width)
            || !(1..=SOURCE_EDGE).contains(&height)
        {
            return None;
        }
        if icon {
            if self.icons >= ICON_SLOTS || picture.pixels.len() > ICON_EDGE * ICON_EDGE * 4 {
                return None;
            }
            self.icons += 1;
        } else if self.full() {
            return None;
        }
        let dimensions = (((width - 1) as u32) << 12) | (height - 1) as u32;
        self.used += picture.pixels.len();
        self.decoded.push(picture);
        Some((self.decoded.len() as u32) << 24 | dimensions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_page_wire::{Bounds, Builder};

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
        assert_eq!(
            images.frame().crop(1, area, area, 0, None, &mut out),
            Some(true)
        );
        let frame = out.frame().unwrap();
        assert!(!frame.partial);
        let Some(lumen_page_wire::Item::Raster {
            area: drawn,
            width,
            height,
            rgba,
            ..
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
    fn reuse_tracks_clipping_filtering_and_frame_lifetime() {
        let mut images = Pictures::default();
        let mut icon = buffer((16, 16), 16 * 16 * 4, ColorSpace::RGBA).unwrap();
        icon.samples.fill(233);
        images.retain(icon, (16, 16), 1).unwrap();
        let r = Bounds {
            x: 0,
            y: 0,
            w: 16,
            h: 16,
        };
        let left = Bounds { w: 8, ..r };
        let right = Bounds { x: 8, w: 8, ..r };
        for _ in 0..2 {
            let mut out = Builder::new(800, 600, 0, false, "Effects").unwrap();
            let mut frame = images.frame();
            for (clip, invert, mask) in [
                (left, 0, None),
                (left, 0, None),
                (right, 0, None),
                (right, 255, None),
                (right, 0, Some(0xff001122)),
                (right, 0, Some(0xff001122)),
            ] {
                assert_eq!(frame.crop(1, r, clip, invert, mask, &mut out), Some(true));
            }
            assert_eq!(out.raster_remaining(), MAX_RASTER_BYTES - 4 * 8 * 16 * 4);
            let pixels = out
                .frame()
                .unwrap()
                .items()
                .map(|item| {
                    let lumen_page_wire::Item::Raster { rgba, .. } = item else {
                        panic!()
                    };
                    rgba
                })
                .collect::<Vec<_>>();
            assert_eq!(pixels.len(), 6);
            assert!(core::ptr::eq(pixels[0], pixels[1]));
            assert!(!core::ptr::eq(pixels[1], pixels[2]));
            assert_eq!(&pixels[3][..4], &[22, 22, 22, 233]);
            assert_eq!(&pixels[4][..4], &[0, 17, 34, 233]);
            assert!(core::ptr::eq(pixels[4], pixels[5]));
        }
    }

    #[test]
    fn repeated_small_icons_fit_their_visible_area_in_the_frame() {
        let mut images = Pictures::default();
        let mut icon = buffer((128, 128), 128 * 128 * 4, ColorSpace::RGBA).unwrap();
        icon.samples.fill(233);
        images.retain(icon, (128, 128), 1).unwrap();
        let mut out = Builder::new(800, 600, 0, false, "Icons").unwrap();
        let mut frame_images = images.frame();
        for x in 0..20 {
            let r = Bounds {
                x: x * 30,
                y: 0,
                w: 24,
                h: 24,
            };
            assert_eq!(frame_images.crop(1, r, r, 0, None, &mut out), Some(true));
        }
        assert_eq!(out.raster_remaining(), MAX_RASTER_BYTES - 24 * 24 * 4);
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
            assert_eq!(code, ((i as u32 + 1) << 24) | (2 << 12) | 1);
            assert_eq!(images.decoded[i].pixels.len(), 24);
        }
        assert_eq!(&images.decoded[0].pixels[..4], &[18, 102, 211, 136]);
        assert_eq!(&images.decoded[1].pixels[..4], &[91, 91, 91, 255]);
        let jpeg = &images.decoded[2].pixels[..4];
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
    fn small_vector_controls_do_not_evict_late_photos() {
        let control = br#"<svg width="20" height="20"><circle cx="10" cy="10" r="8"/></svg>"#;
        let mut images = Pictures::default();
        for _ in 0..8 {
            images.vector(control, 12).unwrap();
        }
        for _ in 0..MAX_ENTRIES {
            images.insert(PNG, 1).unwrap();
        }
        assert_eq!(images.used, 8 * 20 * 20 * 4 + MAX_ENTRIES * 24);
        assert!(images.insert(PNG, 1).is_none());
        assert!(images.vector(control, 1).is_none());
        assert_eq!(images.decoded.len(), 32);
    }

    #[test]
    fn late_icons_have_strict_size_and_shared_memory_limits() {
        let mut images = Pictures::default();
        for _ in 0..MAX_ENTRIES {
            images.insert(PNG, 1).unwrap();
        }
        let large = br#"<svg width="33" height="16"><rect width="33" height="16"/></svg>"#;
        assert!(images.vector(large, 1).is_none());
        let dot = br#"<svg width="16" height="16"><circle cx="8" cy="8" r="6"/></svg>"#;
        let mut long = dot.to_vec();
        long.resize(2049, b' ');
        assert!(images.vector(&long, 1).is_none());
        images.used = MAX_RASTER_BYTES - 1024;
        let id = images.vector(dot, 1).unwrap();
        assert_eq!(id >> 24, 25);
        assert_eq!(images.used, MAX_RASTER_BYTES);
        assert!(images.vector(dot, 1).is_none());
    }

    #[test]
    fn large_vectors_share_room_with_small_rasters() {
        let mut images = Pictures::default();
        let data =
            br#"<svg width="640" height="360"><circle cx="90" cy="90" r="80" fill="blue"/></svg>"#;
        for i in 1..=6 {
            let code = images.vector(data, 6).unwrap();
            assert_eq!(code, (i << 24) | (639 << 12) | 359);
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
            assert_eq!(id, index << 24 | 311 << 12 | 199);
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
        assert_eq!(&p.pixels[0..3], &[244, 88, 40]);
        assert!(p.pixels.len() <= MAX_RASTER_BYTES / 2);
    }
}
