use super::{decode_span, read, Canvas, Rect, H, TABLE, W, WALLS};
use crate::ui::blend;

const WIDTH: usize = 64;
const ROW: usize = W / WIDTH;
const SLOTS: usize = 3079;
const MARKS: usize = 2 * ROW * H;
pub const CACHE_WORDS: usize = MARKS + (1 + WIDTH) * SLOTS;
const _: () = assert!(W.is_multiple_of(WIDTH) && CACHE_WORDS * 4 < 1024 * 1024);

pub(super) fn index_row(source: &[u8], y: usize, output: &mut [u32; W], marks: &mut [u32]) {
    let mut at = read(source, TABLE + 4 * y);
    let mut rgb = 0;
    for (x, chunk) in output.chunks_exact_mut(WIDTH).enumerate() {
        let mark = (y * ROW + x) * 2;
        marks[mark] = at as u32;
        marks[mark + 1] = rgb;
        (at, rgb) = decode_span(source, at, rgb, chunk);
    }
    debug_assert_eq!(at, read(source, TABLE + 4 * (y + 1)));
}

pub fn prepare(c: &mut Canvas<'_>, screen: Rect, index: usize, cache: &mut [u32]) {
    if cache.len() < CACHE_WORDS {
        super::background(c, screen, index);
        return;
    }
    cache[MARKS..MARKS + SLOTS].fill(0);
    super::draw_indexed(c, screen, index, &mut cache[..MARKS]);
    if index != 0 {
        c.tint(screen, 0x040405, 82);
    }
}

struct Strips<'a> {
    source: &'static [u8],
    shade: bool,
    marks: &'a [u32],
    tags: &'a mut [u32],
    pixels: &'a mut [u32],
}

impl Strips<'_> {
    #[inline]
    fn strip(&mut self, number: usize) -> &[u32] {
        let slot = number % SLOTS;
        let row = &mut self.pixels[slot * WIDTH..(slot + 1) * WIDTH];
        let tag = number as u32 + 1;
        if self.tags[slot] != tag {
            let at = self.marks[number * 2] as usize;
            let color = self.marks[number * 2 + 1];
            decode_span(self.source, at, color, row);
            if self.shade {
                for pixel in row.iter_mut() {
                    *pixel = blend(*pixel, 0x040405, 82);
                }
            }
            self.tags[slot] = tag;
        }
        row
    }

    fn line(&mut self, src: usize, x: usize, width: usize, mut target: &mut [u32]) {
        if width == W {
            let mut first = x;
            while !target.is_empty() {
                let skip = first % WIDTH;
                let n = (WIDTH - skip).min(target.len());
                let pixels = self.strip(src * ROW + first / WIDTH);
                target[..n].copy_from_slice(&pixels[skip..skip + n]);
                first += n;
                target = &mut target[n..];
            }
            return;
        }
        let mut start = x;
        while !target.is_empty() {
            let tile = (start * W / width) / WIDTH;
            let end = ((tile + 1) * WIDTH * width).div_ceil(W);
            let take = (end - start).min(target.len());
            let pixels = self.strip(src * ROW + tile);
            for (dx, pixel) in target[..take].iter_mut().enumerate() {
                *pixel = pixels[(start + dx) * W / width - tile * WIDTH];
            }
            start += take;
            target = &mut target[take..];
        }
    }
}

pub fn restore(c: &mut Canvas<'_>, screen: Rect, index: usize, cache: &mut [u32]) {
    if cache.len() < CACHE_WORDS || screen.w <= W as i32 / 5 && screen.h <= H as i32 / 5 {
        super::background(c, screen, index);
        return;
    }
    let area = c.clip.intersect(screen);
    if area.empty() {
        return;
    }
    let (marks, entries) = cache.split_at_mut(MARKS);
    let (tags, pixels) = entries.split_at_mut(SLOTS);
    let mut strips = Strips {
        source: WALLS[index % WALLS.len()],
        shade: index != 0,
        marks,
        tags,
        pixels,
    };
    let x = (area.x - screen.x) as usize;
    for y in area.y..area.bottom() {
        let src = (y - screen.y) as usize * H / screen.h as usize;
        let offset = y as usize * c.stride + area.x as usize;
        strips.line(
            src,
            x,
            screen.w as usize,
            &mut c.pixels[offset..offset + area.w as usize],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    #[test]
    fn cached_and_direct_repaints_match_across_sizes_clips_and_wallpaper_switches() {
        let mut cache = vec![u32::MAX; CACHE_WORDS];
        for (w, h) in [(1280, 800), (800, 600), (1366, 768), (1920, 1080)] {
            let screen = Rect::new(0, 0, w as i32, h as i32);
            let mut expected = vec![0; w * h];
            let mut pixels = vec![0; w * h];
            for index in 0..3 {
                super::super::background(
                    &mut Canvas::new(&mut expected, w, h, screen),
                    screen,
                    index,
                );
                prepare(
                    &mut Canvas::new(&mut pixels, w, h, screen),
                    screen,
                    index,
                    &mut cache,
                );
                assert!(pixels == expected);
                for rect in [
                    screen,
                    Rect::new(31, 4, 311, 121),
                    Rect::new(w as i32 - 82, 0, 81, h as i32),
                    Rect::new(63, 49, 1, 1),
                ] {
                    pixels.fill(0xdeadbeef);
                    restore(
                        &mut Canvas::new(&mut pixels, w, h, rect),
                        screen,
                        index,
                        &mut cache,
                    );
                    for y in 0..h {
                        let row = &pixels[y * w..(y + 1) * w];
                        if y < rect.y as usize || y >= rect.bottom() as usize {
                            assert!(row.iter().all(|p| *p == 0xdeadbeef));
                            continue;
                        }
                        let (a, b) = (rect.x as usize, rect.right() as usize);
                        assert_eq!(&row[a..b], &expected[y * w + a..y * w + b]);
                        assert!(row[..a].iter().chain(&row[b..]).all(|p| *p == 0xdeadbeef));
                    }
                }
            }
        }
    }
}
