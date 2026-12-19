mod cache;

use super::{Canvas, Rect};
pub use cache::{prepare, restore, CACHE_WORDS};

static WALLS: [&[u8]; 3] = [
    include_bytes!("../../assets/generated/wall0.rows"),
    include_bytes!("../../assets/generated/wall1.rows"),
    include_bytes!("../../assets/generated/wall2.rows"),
];
const THUMBNAILS: [&[u8]; 3] = [
    include_bytes!("../../assets/generated/wall0.thumb"),
    include_bytes!("../../assets/generated/wall1.thumb"),
    include_bytes!("../../assets/generated/wall2.thumb"),
];
pub const NAMES: [&str; 3] = ["Graphite", "Aurora", "Ember"];
const W: usize = 1280;
const H: usize = 800;
const SHORT: usize = 240;
const LOOKUP: usize = 4 * (SHORT + 256 * (255 - SHORT));
const PREFIX: usize = 11;
const TABLE: usize = LOOKUP + 2 * (1 << PREFIX);
const DATA: usize = TABLE + 4 * (H + 1);

#[inline(always)]
fn read(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize
}

fn decode_span(source: &[u8], mut at: usize, mut rgb: u32, output: &mut [u32]) -> (usize, u32) {
    for out in output {
        let pos = DATA + (at >> 3);
        let bits = u64::from_le_bytes(source[pos..pos + 8].try_into().unwrap()) >> (at & 7);
        let index = LOOKUP + 2 * (bits as usize & ((1 << PREFIX) - 1));
        let token = source[index] as usize;
        let length = source[index + 1] as usize;
        at += length;
        let delta = if token < SHORT {
            read(source, token * 4) as u32
        } else if token < 255 {
            let code = SHORT + (token - SHORT) * 256 + ((bits >> length) as usize & 255);
            at += 8;
            read(source, code * 4) as u32
        } else {
            let value = (bits >> length) as u32;
            at += 24;
            ((value & 0xff0000) << 4) | ((value & 0xff00) << 2) | (value & 255)
        };

        rgb = (rgb + delta) & 0x0ff3_fcff;
        *out = ((rgb >> 4) & 0xff0000) | ((rgb >> 2) & 0xff00) | (rgb & 255);
    }
    (at, rgb)
}

fn decode(source: &[u8], y: usize, output: &mut [u32; W]) {
    let (at, _) = decode_span(source, read(source, TABLE + 4 * y), 0, output);
    debug_assert_eq!(at, read(source, TABLE + 4 * (y + 1)));
}

pub fn background(c: &mut Canvas<'_>, rect: Rect, index: usize) {
    draw(c, rect, index);
    if index != 0 {
        c.tint(rect, 0x040405, 82);
    }
}

pub fn draw(c: &mut Canvas<'_>, rect: Rect, index: usize) {
    draw_indexed(c, rect, index, &mut []);
}

fn draw_indexed(c: &mut Canvas<'_>, rect: Rect, index: usize, marks: &mut [u32]) {
    let area = c.clip.intersect(rect);
    if area.empty() {
        return;
    }
    let id = index % WALLS.len();
    let (w, h) = (rect.w as usize, rect.h as usize);
    let first = (area.x - rect.x) as usize;
    let mut render = |src, dst: &mut [u32; W]| {
        if marks.is_empty() {
            decode(WALLS[id], src, dst);
        } else {
            cache::index_row(WALLS[id], src, dst, marks);
        }
    };
    let mut row = [0; W];
    let mut previous = usize::MAX;
    for y in area.y..area.bottom() {
        let top = (y - rect.y) as usize;
        let offset = y as usize * c.stride + area.x as usize;
        let dst = &mut c.pixels[offset..offset + area.w as usize];
        if w == W && h == H && dst.len() == W {
            render(top, dst.try_into().unwrap());
        } else if w <= W / 5 && h <= H / 5 {
            let data = &THUMBNAILS[id][top * (H / 5) / h * (W / 5) * 3..];
            for (dx, p) in dst.iter_mut().enumerate() {
                let at = (first + dx) * (W / 5) / w * 3;
                *p = (data[at] as u32) << 16 | (data[at + 1] as u32) << 8 | data[at + 2] as u32;
            }
        } else {
            let src = top * H / h;
            if src != previous {
                render(src, &mut row);
                previous = src;
            }
            if w == W {
                dst.copy_from_slice(&row[first..first + area.w as usize]);
            } else {
                for (dx, p) in dst.iter_mut().enumerate() {
                    *p = row[(first + dx) * W / w];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_size_assets_are_lossless_for_every_row() {
        let originals: [&[u8]; 3] = [
            include_bytes!("../../assets/generated/wall0.rgb"),
            include_bytes!("../../assets/generated/wall1.rgb"),
            include_bytes!("../../assets/generated/wall2.rgb"),
        ];
        for (i, original) in originals.iter().enumerate() {
            let mut row = [0; W];
            for y in 0..H {
                decode(WALLS[i], y, &mut row);
                for (p, bytes) in row.iter().zip(original[y * 3 * W..].chunks_exact(3)) {
                    assert_eq!(*p, u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]));
                }
            }
        }
    }
}
