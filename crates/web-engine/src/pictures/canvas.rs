use super::{scale, Picture, Pictures, MAX_EDGE};

const PIXELS: usize = 256 * 1024;
const PREVIEW: usize = 192 * 1024;

impl Pictures {
    pub fn canvas(&mut self, slot: u32, width: usize, height: usize, rgba: &[u8]) -> Option<u32> {
        let slot = (slot as usize).checked_sub(1)?;
        let previous = *self.canvases.get(slot)?;
        if !(1..=MAX_EDGE).contains(&width)
            || !(1..=MAX_EDGE).contains(&height)
            || width * height > PIXELS
            || width * height * 4 != rgba.len()
        {
            return None;
        }
        let index = usize::from(previous).wrapping_sub(1);
        let old = self.decoded.get(index).map_or(0, |p| p.pixels.len());
        let budget = (self.remaining() + old).min(PREVIEW);
        let [w, h] = Picture::dimensions(width, height, budget)?;
        let id = if previous == 0 {
            let picture = Picture::scaled(w, h, budget)?;
            let id = (self.store(picture, (width, height))? >> 24) as u8;
            self.canvases[slot] = id;
            id
        } else {
            let target = self.decoded.get_mut(index)?;
            if [target.width as usize, target.height as usize] != [w, h] {
                let picture = Picture::scaled(w, h, budget)?;
                self.used = self.used - old + picture.pixels.len();
                *target = picture;
            }
            previous
        };
        let dest = &mut self.decoded[usize::from(id) - 1].pixels;
        if [width, height] == [w, h] {
            dest.copy_from_slice(rgba);
        } else {
            scale::reduce(
                [width, height],
                [w, h],
                |x, y| {
                    let at = (y * width + x) * 4;
                    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
                },
                dest,
                4,
            );
        }
        Some(u32::from(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn redrawing_and_resizing_replaces_only_the_canvas_pixels() {
        let mut images = Pictures::default();
        let space = images.remaining();
        let first = images.canvas(1, 2, 1, &[72; 8]).unwrap();
        let other = images.canvas(2, 1, 1, &[11; 4]).unwrap();
        assert_ne!(first, other);
        for i in 0..96 {
            assert_eq!(images.canvas(1, 2, 1, &[i; 8]), Some(first));
        }
        assert_eq!(images.decoded.len(), 2);
        assert_eq!(images.decoded[0].pixels, [95; 8]);
        assert_eq!(images.decoded[1].pixels, [11; 4]);
        assert_eq!(images.canvas(1, 1, 1, &[22; 4]), Some(first));
        assert_eq!(images.remaining(), space - 8);
        assert_eq!(images.decoded[0].pixels, [22; 4]);
    }

    #[test]
    fn canvas_dimensions_and_memory_are_bounded_before_use() {
        let mut images = Pictures::default();
        for (slot, w, h) in [
            (0, 1, 1),
            (9, 1, 1),
            (1, 0, 1),
            (1, usize::MAX, 1),
            (1, 1, 2),
        ] {
            assert!(images.canvas(slot, w, h, &[0; 4]).is_none());
        }
        assert!(images
            .canvas(1, 2048, 129, &vec![0; 2048 * 129 * 4])
            .is_none());
        assert_eq!(images.used, 0);
        let large = vec![255; PIXELS * 4];
        assert_eq!(images.canvas(8, 512, 512, &large), Some(1));
        assert!((4..=PREVIEW).contains(&images.used));
        assert!(images.decoded[0].pixels.iter().all(|&v| v == 255));
    }
}
