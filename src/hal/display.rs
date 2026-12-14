use super::{arena::Arena, graphics::Driver, uefi::Video};
use lumen::devices::pixel::Format;
use lumen::ui::{wallpaper, Canvas, Damage, Icon, Point, Rect};

#[derive(Default, Clone, Copy)]
pub struct Counters {
    pub frames: u64,
    pub pixels: u64,
    pub cursor_moves: u64,
}

pub struct Display {
    video: Video,
    driver: Driver,
    buffer: &'static mut [u32],
    wallpaper: &'static mut [u8],
    current: Option<usize>,
    pointer: Option<Point>,
    pub counters: Counters,
}

impl Display {
    pub fn new(video: Video, driver: Driver, arena: &mut Arena) -> Self {
        let count = video.width * video.height;
        let buffer = arena.frame(count).expect("display buffer");
        let wallpaper = Self::cache(count, arena);
        Self {
            video,
            driver,
            buffer,
            wallpaper,
            current: None,
            pointer: None,
            counters: Counters::default(),
        }
    }

    fn cache(count: usize, arena: &mut Arena) -> &'static mut [u8] {
        if arena.cache_wallpaper() {
            if let Some(size) = count
                .checked_mul(3)
                .and_then(|n| n.checked_next_multiple_of(super::arena::PAGE))
            {
                if let Some(frame) = arena.scratch(size) {
                    return frame;
                }
            }
        }
        &mut []
    }

    pub fn drop_cache(&mut self, arena: &mut Arena) {
        arena.release(core::mem::take(&mut self.wallpaper));
    }

    pub fn change_mode(&mut self, mode: lumen::devices::Resolution, arena: &mut Arena) -> bool {
        let (width, height) = mode.size();
        if self.video.width == width && self.video.height == height {
            return true;
        }
        if !self.driver.switchable {
            return false;
        }
        let Some(buffer) = arena.frame(width * height).or_else(|| {
            self.drop_cache(arena);
            arena.frame(width * height)
        }) else {
            return false;
        };
        let wallpaper = Self::cache(width * height, arena);

        let Some(video) = self.driver.apply(mode, self.video) else {
            arena.release_pixels(buffer);
            arena.release(wallpaper);
            return false;
        };
        arena.release_pixels(core::mem::replace(&mut self.buffer, buffer));
        arena.release(core::mem::replace(&mut self.wallpaper, wallpaper));
        self.video = video;
        self.current = None;
        self.pointer = None;
        true
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.video.width as i32, self.video.height as i32)
    }

    pub fn compose(
        &mut self,
        damage: Rect,
        wall: usize,
        opaque: bool,
        paint: impl FnOnce(&mut Canvas<'_>),
    ) -> Rect {
        let bounds = self.bounds();
        let stride = self.video.width;
        let h = self.video.height;
        let mut area = damage.intersect(bounds);
        let changed = self.current != Some(wall);
        if changed {
            wallpaper::background(
                &mut Canvas::new(&mut self.buffer[..stride * h], stride, h, bounds),
                bounds,
                wall,
            );
            if !self.wallpaper.is_empty() {
                wallpaper::store(
                    &self.buffer[..stride * h],
                    &mut self.wallpaper[..stride * h * 3],
                );
            }
            self.current = Some(wall);
            area = bounds;
        }
        if area.empty() {
            return area;
        }

        if !changed && (!opaque || area != damage) {
            if self.wallpaper.is_empty() {
                wallpaper::background(
                    &mut Canvas::new(&mut self.buffer[..stride * h], stride, h, area),
                    bounds,
                    wall,
                );
            } else if area.w == stride as i32 {
                let range = area.y as usize * stride..area.bottom() as usize * stride;
                wallpaper::restore(
                    &self.wallpaper[range.start * 3..range.end * 3],
                    &mut self.buffer[range],
                );
            } else {
                for y in area.y..area.bottom() {
                    let from = y as usize * stride + area.x as usize;
                    let to = from + area.w as usize;
                    wallpaper::restore(
                        &self.wallpaper[from * 3..to * 3],
                        &mut self.buffer[from..to],
                    );
                }
            }
        }
        paint(&mut Canvas::new(
            &mut self.buffer[..stride * h],
            stride,
            h,
            area,
        ));
        area
    }

    fn copy(&mut self, area: Rect) {
        let area = area.intersect(self.bounds());
        if area.empty() {
            return;
        }
        for y in area.y as usize..area.bottom() as usize {
            let from = y * self.video.width + area.x as usize;
            let src = &self.buffer[from..from + area.w as usize];
            let to = y * self.video.stride + area.x as usize;

            unsafe {
                let format = self.video.format;
                if format == Format::Bgrx {
                    let dst = (self.video.address as *mut u32).add(to);
                    core::ptr::copy_nonoverlapping(src.as_ptr(), dst, src.len());
                } else {
                    let stride = format.bytes();
                    let dst = (self.video.address as *mut u8).add(to * stride);
                    for (i, &c) in src.iter().enumerate() {
                        let bytes = format.packed(c, i + area.x as usize, y).to_le_bytes();
                        for (j, &byte) in bytes[..stride].iter().enumerate() {
                            dst.add(i * stride + j).write_volatile(byte);
                        }
                    }
                }
            }
        }
        self.counters.pixels += area.pixels();
        self.driver.present(area);
    }

    pub fn present(&mut self, changes: impl Into<Damage>, point: Point) {
        let changes = changes.into();
        let areas = changes.rectangles();
        if !areas.is_empty() {
            self.counters.frames += 1;
        }
        const SIZE: i32 = 32;
        let cursor = |p: Point| Rect::new(p.x - 2, p.y - 2, SIZE, SIZE);
        let tile = cursor(point).intersect(self.bounds());
        let moved = self.pointer != Some(point);
        if moved {
            if let Some(old) = self.pointer {
                let rect = cursor(old).intersect(self.bounds());
                if !areas.iter().any(|r| rect.intersect(*r) == rect) {
                    self.copy(rect);
                }
            }
            self.pointer = Some(point);
            self.counters.cursor_moves += 1;
        }
        for &rect in areas {
            self.copy(rect);
        }
        if !moved && areas.iter().all(|r| tile.intersect(*r).empty()) {
            return;
        }
        let mut saved = [0u32; 1024];
        let stride = self.video.width;
        let w = tile.w as usize;
        let rows = || (tile.y..tile.bottom()).enumerate();
        for (i, y) in rows() {
            let start = y as usize * stride + tile.x as usize;
            saved[i * w..(i + 1) * w].copy_from_slice(&self.buffer[start..start + w]);
        }
        let mut canvas = Canvas::new(
            &mut self.buffer[..stride * self.video.height],
            stride,
            self.video.height,
            tile,
        );
        canvas.icon(Icon::Pointer, point.x - 2, point.y - 2, SIZE);
        self.copy(tile);
        for (i, y) in rows() {
            let start = y as usize * stride + tile.x as usize;
            self.buffer[start..start + w].copy_from_slice(&saved[i * w..(i + 1) * w]);
        }
    }
}
