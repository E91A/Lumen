use super::{blend, Canvas, Color, Rect};

include!("../../assets/generated/names.rs");

static ICONS: &[u8] = include_bytes!("../../assets/generated/icons.pal");
static SYMBOLS: &[u8] = include_bytes!("../../assets/generated/symbols.rows");

const SYMBOL_SIZES: [i32; 6] = [14, 16, 18, 20, 24, 32];

fn palette(index: usize) -> [u8; 4] {
    let p = usize::from(ICONS[1024 + index]) * 4;
    [ICONS[p], ICONS[p + 1], ICONS[p + 2], ICONS[p + 3]]
}

fn rows(tile: usize, size: usize) -> impl Iterator<Item = (i32, &'static [u8])> {
    let mut offset =
        u32::from_le_bytes(SYMBOLS[tile * 4..tile * 4 + 4].try_into().unwrap()) as usize;
    (0..size).map(move |_| {
        let first = SYMBOLS[offset] as i32;
        let width = usize::from(SYMBOLS[offset + 1]);
        offset += 2;
        let data = &SYMBOLS[offset..offset + width];
        offset += width;
        (first, data)
    })
}

fn sheet(index: usize, side: i32, sizes: &[i32]) -> (usize, i32) {
    let mut offset = 0;
    let mut best = (0, sizes[0]);
    for &s in sizes {
        if s.abs_diff(side) < best.1.abs_diff(side) {
            best = (offset, s);
        }
        offset += (s * s) as usize;
    }
    (index * offset + best.0, best.1)
}

impl Canvas<'_> {
    pub fn icon(&mut self, icon: Icon, x: i32, y: i32, size: i32) {
        let (offset, n) = sheet(icon as usize, size, &[20, 32, 48, 64, 80]);
        let x = x + (size - n) / 2;
        let y = y + (size - n) / 2;
        let size = n;
        let rect = Rect::new(x, y, size, size).intersect(self.clip);
        if rect.empty() {
            return;
        }
        for py in rect.y..rect.bottom() {
            for px in rect.x..rect.right() {
                let idx = offset + ((py - y) * size + px - x) as usize;
                let [r, g, b, a] = palette(idx);
                if a == 0 {
                    continue;
                }
                let color = (r as u32) << 16 | (g as u32) << 8 | b as u32;
                let i = py as usize * self.stride + px as usize;

                self.pixels[i] = if a == 255 {
                    color
                } else {
                    color + blend(self.pixels[i], 0, a)
                };
            }
        }
    }

    pub fn symbol(&mut self, symbol: Symbol, r: Rect, size: i32, color: Color) {
        let (variant, &size) = SYMBOL_SIZES
            .iter()
            .enumerate()
            .min_by_key(|(_, n)| n.abs_diff(size))
            .unwrap();
        let tile = symbol as usize * SYMBOL_SIZES.len() + variant;
        let x = r.x + (r.w - size) / 2;
        let y = r.y + (r.h - size) / 2;
        let rect = Rect::new(x, y, size, size).intersect(self.clip);
        if rect.empty() {
            return;
        }
        for (dy, (first, alpha)) in rows(tile, size as usize).enumerate() {
            let py = y + dy as i32;
            if py < rect.y {
                continue;
            }
            if py >= rect.bottom() {
                break;
            }
            let origin = x + first;
            let left = origin.max(rect.x);
            let right = (origin + alpha.len() as i32).min(rect.right());
            for px in left..right {
                let a = alpha[(px - origin) as usize];
                if a != 0 {
                    self.pixel(px, py, color, a);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn compact_artwork_matches_every_original_sample() {
        use super::*;
        let raw = include_bytes!("../../assets/generated/icons.rgba");
        assert_eq!(raw.len(), (ICONS.len() - 1024) * 4);
        for (idx, expected) in raw.chunks_exact(4).enumerate() {
            assert_eq!(palette(idx), expected);
        }
        let masks = include_bytes!("../../assets/generated/symbols.a8");
        let mut pos = 0;
        for (tile, &side) in SYMBOL_SIZES.iter().cycle().enumerate() {
            if pos == masks.len() {
                break;
            }
            for (first, data) in rows(tile, side as usize) {
                let mut row = [0; 32];
                row[first as usize..first as usize + data.len()].copy_from_slice(data);
                let end = pos + side as usize;
                assert_eq!(&row[..side as usize], &masks[pos..end]);
                pos = end;
            }
        }
        assert_eq!(pos, masks.len());
    }

    #[test]
    fn intermediate_icon_sizes_use_a_real_tile() {
        let sizes = [14, 16, 18, 20, 24, 32];
        let stride: usize = sizes.iter().map(|n| (n * n) as usize).sum();
        for size in 0..=48 {
            let (index, n) = super::sheet(3, size, &sizes);
            assert!(sizes.contains(&n));
            assert!(index >= stride * 3 && index + (n * n) as usize <= stride * 4);
            assert!(sizes
                .iter()
                .all(|other| other.abs_diff(size) >= n.abs_diff(size)));
        }
    }
}
