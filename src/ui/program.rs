use super::{blend, Canvas, Rect};
use crate::compat::pe::{ICON_PIXELS, ICON_SIDE};

impl Canvas<'_> {
    pub fn program_icon(&mut self, cell: Rect, pixels: &[u32]) -> bool {
        if pixels.len() != ICON_PIXELS || !pixels.iter().any(|pixel| pixel >> 24 != 0) {
            return false;
        }
        let side = ICON_SIDE as i32;
        let target = cell.at((cell.w - side) / 2, (cell.h - side) / 2, side, side);
        let visible = self.clip.intersect(cell).intersect(target);
        for y in visible.y..visible.bottom() {
            for x in visible.x..visible.right() {
                let index = ((y - target.y) * side + (x - target.x)) as usize;
                let dst = &mut self.pixels[y as usize * self.stride + x as usize];
                let src = pixels[index];
                *dst = blend(*dst, src & 0xffffff, (src >> 24) as u8);
            }
        }
        true
    }
}
