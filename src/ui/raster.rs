use super::{blend, Canvas, Rect};

impl Canvas<'_> {
    pub(crate) fn rgba(&mut self, rect: Rect, width: u16, height: u16, bytes: &[u8]) {
        let visible = rect.intersect(self.clip);
        if visible.empty() || !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
            return;
        }
        let (w, h) = (usize::from(width), usize::from(height));
        if bytes.len() != w * h * 4 {
            return;
        }
        let (dw, dh) = (rect.w as usize, rect.h as usize);

        let step_x = ((w as u64) << 24) / (dw as u64);
        let start = step_x * (visible.x - rect.x) as u64 + step_x / 2;
        for y in visible.y..visible.bottom() {
            let sy = ((y - rect.y) as usize * 2 + 1) * h / (2 * dh);
            let row = &bytes[sy * w * 4..(sy + 1) * w * 4];
            let line = y as usize * self.stride + visible.x as usize;
            let mut u = start;
            for pixel in &mut self.pixels[line..line + visible.w as usize] {
                let i = (u >> 24) as usize * 4;
                let [r, g, b, a] = [row[i], row[i + 1], row[i + 2], row[i + 3]];
                if a != 0 {
                    let color = u32::from_be_bytes([0, r, g, b]);
                    *pixel = blend(*pixel, color, a);
                }
                u += step_x;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_and_full_composites_match_at_fractional_scale() {
        let src = [
            252, 0, 0, 255, 0, 250, 0, 0, 0, 0, 248, 128, 200, 210, 220, 255,
        ];
        let bounds = Rect::new(0, 0, 11, 7);
        let destination = Rect::new(-1, -2, 11, 8);
        let mut full = [0xabcdef; 77];
        let mut pieces = full;
        Canvas::new(&mut full, 11, 7, bounds).rgba(destination, 2, 2, &src);
        for x in 0..11 {
            Canvas::new(&mut pieces, 11, 7, Rect::new(x, 0, 1, 7)).rgba(destination, 2, 2, &src);
        }
        assert_eq!(pieces, full);
        assert_eq!(full[0], 0xfc0000);
        assert_eq!(full[7], 0xabcdef);
        assert_eq!(full[33], blend(0xabcdef, 248, 128));
        assert_eq!(full[54], 0xabcdef);
        assert_eq!(full[64], 0xc8d2dc);
        let mut canvas = Canvas::new(&mut pieces, 11, 7, bounds);
        for (w, h) in [(0, 2), (2, 0), (2, 7), (u16::MAX, 10)] {
            canvas.rgba(destination, w, h, &src);
        }
        assert_eq!(pieces, full);
    }
}
