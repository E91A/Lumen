use super::{alpha_mask, invert_pixels, scale, Picture, Pictures};
use alloc::vec::Vec;
use lumen_page_wire::{Bounds, Builder, ImageArea, Item, Photo, RasterId};

#[derive(PartialEq, Eq)]
struct ImageKey {
    index: u8,
    crop: [u16; 4],
    size: [u16; 2],
    invert: u8,
    mask: Option<u32>,
}

pub struct FrameImages<'a> {
    source: &'a Pictures,
    drawn: Vec<(ImageKey, RasterId)>,
}

impl Pictures {
    pub fn frame(&self) -> FrameImages<'_> {
        FrameImages {
            source: self,
            drawn: Vec::new(),
        }
    }
}

impl FrameImages<'_> {
    pub fn labels(&self, index: u8) -> &[crate::vector::Label] {
        self.source.labels(index)
    }

    pub fn crop(
        &mut self,
        index: u8,
        image: Bounds,
        clip: impl Into<ImageArea>,
        invert: u8,
        mask: Option<u32>,
        out: &mut Builder,
    ) -> Option<bool> {
        let Some(p) = self.source.decoded.get(usize::from(index).wrapping_sub(1)) else {
            return Some(false);
        };
        if image.w <= 0 || image.h <= 0 {
            return Some(false);
        }
        let ImageArea {
            bounds: clip,
            radius,
        } = clip.into();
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
        let radius = if area == clip { radius } else { 0 };
        let placement = area.rounded(radius);

        fn cut(start: i32, len: i32, full: i32, source: u16) -> (usize, usize) {
            let ratio = |n: i32| (n * i32::from(source) + full / 2) / full;
            let a = ratio(start).min(i32::from(source) - 1);
            let b = ratio(start + len).max(a + 1).min(i32::from(source));
            (a as usize, b as usize)
        }

        let (x0, x1) = cut(x - image.x, w, image.w, p.width);
        let (y0, y1) = cut(y - image.y, h, image.h, p.height);
        let source_size = [x1 - x0, y1 - y0];
        let key = ImageKey {
            index,
            crop: [x0 as u16, y0 as u16, x1 as u16, y1 as u16],
            size: [
                source_size[0].min(w as usize) as u16,
                source_size[1].min(h as usize) as u16,
            ],
            invert,
            mask,
        };
        if let Some((_, id)) = self.drawn.iter().find(|(prev, _)| *prev == key) {
            return out.repeat_raster(placement, *id);
        }
        if p.compressed {
            let size = if mask.is_some() { 4 } else { p.pixels.len() };
            if !out.raster_fits(area, size) {
                out.mark_partial();
                return Some(false);
            }
            if let Some(color) = mask {
                let [a, r, g, b] = color.to_be_bytes();
                let pixels = out.raster_from(placement, 1, 1, &[r, g, b, a], 4)?;
                invert_pixels(pixels, invert);
            } else {
                let image = Photo::new([p.width, p.height], key.crop, invert, &p.pixels)?;
                out.push(Item::Photo {
                    area,
                    radius,
                    image,
                })?;
            }
            if let Some(id) = out.last_raster() {
                self.drawn.push((key, id));
            }
            return Some(true);
        }
        let Some([width, height]) = Picture::dimensions(
            usize::from(key.size[0]),
            usize::from(key.size[1]),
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
        let source = p.pixels.get(y0 * stride + x0 * 4..)?;
        let pixels = if source_size == [width, height] {
            out.raster_from(placement, width as u16, height as u16, source, stride)?
        } else {
            let target = out.raster_mut(placement, width as u16, height as u16)?;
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
        if let Some(id) = out.last_raster() {
            self.drawn.push((key, id));
        }
        Some(true)
    }
}
