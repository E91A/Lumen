use super::{
    arena::Arena,
    graphics::{Driver, ModeError},
    uefi::Video,
};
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
    wallpaper: &'static mut [u32],
    current: Option<usize>,
    pointer: Option<Point>,
    pub counters: Counters,
}

impl Display {
    pub fn new(
        video: Video,
        driver: Driver,
        buffer: &'static mut [u32],
        arena: &mut Arena,
    ) -> Self {
        assert!(buffer.len() >= video.width * video.height);
        let wallpaper = Self::cache(arena);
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

    fn cache(arena: &mut Arena) -> &'static mut [u32] {
        if arena.cache_wallpaper() {
            arena.frame(wallpaper::CACHE_WORDS).unwrap_or_default()
        } else {
            &mut []
        }
    }

    pub fn drop_cache(&mut self, arena: &mut Arena) {
        arena.release_pixels(core::mem::take(&mut self.wallpaper));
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

        let video = match self.driver.apply(mode, self.video, buffer) {
            Ok(video) => video,
            Err(ModeError::Unchanged) => {
                arena.release_pixels(buffer);
                return false;
            }
            Err(ModeError::BackingInUse) => return false,
        };
        arena.release_pixels(core::mem::replace(&mut self.buffer, buffer));
        if self.wallpaper.is_empty() {
            self.wallpaper = Self::cache(arena);
        }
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
        cover: Rect,
        paint: impl FnOnce(&mut Canvas<'_>),
    ) -> Rect {
        let bounds = self.bounds();
        let stride = self.video.width;
        let h = self.video.height;
        let mut area = damage.intersect(bounds);
        let changed = self.current != Some(wall);
        if changed {
            wallpaper::prepare(
                &mut Canvas::new(&mut self.buffer[..stride * h], stride, h, bounds),
                bounds,
                wall,
                self.wallpaper,
            );
            self.current = Some(wall);
            area = bounds;
        } else if area.empty() {
            return area;
        } else {
            for visible in area.outside(cover) {
                wallpaper::restore(
                    &mut Canvas::new(&mut self.buffer[..stride * h], stride, h, visible),
                    bounds,
                    wall,
                    self.wallpaper,
                );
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
        if self.driver.direct() {
            assert_eq!(self.video.address, self.buffer.as_ptr() as usize);
        } else {
            self.blit(area);
        }
        self.counters.pixels += area.pixels();
        self.driver.present(area);
    }

    fn blit(&self, area: Rect) {
        let format = self.video.format;
        if format == Format::Bgrx
            && area.w as usize == self.video.width
            && self.video.stride == self.video.width
        {
            let start = area.y as usize * self.video.width;
            let end = area.bottom() as usize * self.video.width;
            let src = &self.buffer[start..end];
            unsafe {
                let dst = (self.video.address as *mut u32).add(start);
                core::ptr::copy_nonoverlapping(src.as_ptr(), dst, src.len());
            }
            return;
        }
        for y in area.y as usize..area.bottom() as usize {
            let from = y * self.video.width + area.x as usize;
            let src = &self.buffer[from..from + area.w as usize];
            let to = y * self.video.stride + area.x as usize;

            unsafe {
                if format == Format::Bgrx {
                    let dst = (self.video.address as *mut u32).add(to);
                    core::ptr::copy_nonoverlapping(src.as_ptr(), dst, src.len());
                } else if format == Format::Rgbx && self.video.address.is_multiple_of(4) {
                    let dst = (self.video.address as *mut u32).add(to);
                    for (i, &c) in src.iter().enumerate() {
                        dst.add(i)
                            .write_volatile(Format::Rgbx.packed(c, i + area.x as usize, y));
                    }
                } else if format.bytes() == 2 && self.video.address.is_multiple_of(2) {
                    let dst = (self.video.address as *mut u16).add(to);
                    for (i, &c) in src.iter().enumerate() {
                        dst.add(i)
                            .write_volatile(format.packed(c, i + area.x as usize, y) as u16);
                    }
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
    }

    pub fn present(&mut self, changes: impl Into<Damage>, point: Point) {
        let changes = changes.into();
        let areas = changes.rectangles();
        let moved = self.pointer != Some(point);
        if !moved && areas.is_empty() {
            return;
        }
        if !areas.is_empty() {
            self.counters.frames += 1;
        }
        const SIZE: i32 = 32;
        let cursor = |p: Point| Rect::new(p.x - 2, p.y - 2, SIZE, SIZE);
        let tile = cursor(point).intersect(self.bounds());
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
        if !moved && areas.iter().all(|r| tile.intersect(*r).empty()) {
            for &rect in areas {
                self.copy(rect);
            }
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
        for &rect in areas {
            self.copy(rect);
        }
        if !areas.iter().any(|r| tile.intersect(*r) == tile) {
            self.copy(tile);
        }
        for (i, y) in rows() {
            let start = y as usize * stride + tile.x as usize;
            self.buffer[start..start + w].copy_from_slice(&saved[i * w..(i + 1) * w]);
        }
    }
}
