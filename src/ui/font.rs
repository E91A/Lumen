mod fallback;
mod mask;
use super::{
    type_metrics::{self, Face},
    Canvas, Color, Rect,
};

const ATLAS_LEN: usize = include_bytes!("../../assets/generated/type.bin").len();
static ATLAS: [u8; ATLAS_LEN] = *include_bytes!("../../assets/generated/type.bin");
const COUNT: usize = 191 + 19;
const FACES: usize = Font::Caption as usize + 1;
const RECORD: usize = 10;

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Tiny,
    Small,
    SmallBold,
    Body,
    Bold,
    Text,
    Strong,
    Medium,
    Heading,
    Title,
    Large,
    Display,
    Hero,
    Mono,
    Code,
    Reading,
    Lead,
    Subheading,
    Headline,
    Banner,
    Showcase,
    Clock,
    Date,
    Light,
    Caption,
}

#[derive(Clone, Copy)]
enum Coverage {
    Primary,
    Packed,
    Bitmap,
    Extended(u8, u8),
}

struct Glyph {
    coverage: Coverage,
    offset: usize,
    advance: i32,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Font {
    pub fn size(self) -> i32 {
        [
            11, 12, 12, 13, 13, 14, 14, 15, 16, 18, 22, 28, 36, 14, 13, 16, 18, 24, 32, 48, 60,
            108, 19, 14, 11,
        ][self as usize]
    }

    fn glyph(self, ch: char) -> Glyph {
        let id = match type_metrics::face(ch, self.size()) {
            Face::Primary(id) => id,
            Face::Extended { index, advance } => {
                return fallback::extended(index, advance, self.size())
            }
            Face::Bitmap { index, advance } => {
                return fallback::bitmap(index, advance, self.size())
            }
        };
        let idx = (self as usize * COUNT + id) * RECORD;
        let r = &ATLAS[idx..idx + RECORD];
        let address = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        Glyph {
            coverage: if address >> 31 == 0 {
                Coverage::Primary
            } else {
                Coverage::Packed
            },
            offset: COUNT * FACES * RECORD + (address & 0x7fff_ffff) as usize,
            advance: u16::from_le_bytes([r[4], r[5]]) as i32,
            left: r[6] as i8 as i32,
            top: r[7] as i8 as i32,
            width: r[8] as i32,
            height: r[9] as i32,
        }
    }

    pub(crate) fn edit_bounds(
        self,
        old: &str,
        new: &str,
        before: Option<usize>,
        after: Option<usize>,
    ) -> Rect {
        let mut area = Rect::default();
        if old != new {
            let mut start = 0;
            let mut pen = 0;
            for (a, b) in old.chars().zip(new.chars()) {
                if a != b {
                    break;
                }
                start += a.len_utf8();
                pen += self.glyph(a).advance;
            }
            for line in [old, new] {
                let mut advance = pen;
                for ch in line[start..].chars() {
                    let glyph = self.glyph(ch);
                    let left = ((advance + 32) >> 6) + glyph.left;
                    let top = self.size() + glyph.top;
                    area = area.union(Rect::new(left, top, glyph.width, glyph.height));
                    advance += glyph.advance;
                }
            }
        }
        let x1 = before.map(|i| self.width(&old[..i]));
        let x2 = after.map(|i| self.width(&new[..i]));
        if x1 != x2 {
            for x in [x1, x2].into_iter().flatten() {
                area = area.union(Rect::new(x, -2, 3, self.size() + 8));
            }
        }
        area
    }

    pub fn width(self, text: &str) -> i32 {
        (text.chars().map(|ch| self.glyph(ch).advance).sum::<i32>() + 32) / 64
    }

    pub fn suffix(self, text: &str, pixels: i32) -> usize {
        let mut cursor = 0;
        for (byte, ch) in text.char_indices().rev() {
            cursor += self.glyph(ch).advance;
            if (cursor + 32) / 64 > pixels {
                return byte + ch.len_utf8();
            }
        }
        0
    }

    pub fn caret_at(self, text: &str, pixels: i32) -> usize {
        let at = pixels.clamp(0, 65535) * 64;
        let mut x = 0;
        for (byte, ch) in text.char_indices() {
            let width = self.glyph(ch).advance;
            if at < x + width / 2 {
                return byte;
            }
            x += width;
        }
        text.len()
    }

    pub fn fit(self, text: &str, pixels: i32) -> usize {
        let mut cursor = 0;
        for (byte, ch) in text.char_indices() {
            cursor += self.glyph(ch).advance;
            if (cursor + 32) / 64 > pixels {
                return byte;
            }
        }
        text.len()
    }
}

impl Canvas<'_> {
    pub fn text(&mut self, x: i32, y: i32, s: &str, font: Font, color: Color) {
        self.spaced_text(x, y, s, font, color, 0)
    }

    pub(crate) fn spaced_text(
        &mut self,
        x: i32,
        y: i32,
        s: &str,
        font: Font,
        color: Color,
        spacing: i8,
    ) {
        let extra = (font.size() / 3).max(12);
        if self.clip.empty()
            || y > self.clip.bottom() + extra
            || y + font.size() + extra < self.clip.y
        {
            return;
        }
        let mut advance = 0;
        for ch in s.chars() {
            let g = font.glyph(ch);
            let left = x + ((advance + 32) >> 6) + g.left;
            let top = y + font.size() + g.top;
            if left > self.clip.right() {
                break;
            }
            let bounds = Rect::new(left, top, g.width, g.height).intersect(self.clip);
            if !bounds.empty() {
                match g.coverage {
                    Coverage::Primary | Coverage::Packed => {
                        mask::draw(self, &g, left, top, bounds, color)
                    }
                    _ => fallback::draw(self, &g, left, top, bounds, color),
                }
            }
            advance += type_metrics::spaced(g.advance, spacing);
        }
    }

    pub fn label(&mut self, r: Rect, s: &str, font: Font, color: Color) {
        let x = r.x + (r.w - font.width(s)) / 2;
        self.text(x, r.y + (r.h - font.size()) / 2 - 2, s, font, color);
    }

    pub fn truncate(&mut self, r: Rect, s: &str, font: Font, color: Color) {
        let y = r.y + (r.h - font.size()) / 2 - 2;
        if font.width(s) <= r.w {
            self.text(r.x, y, s, font, color);
            return;
        }
        let n = font.fit(s, r.w - font.width("…"));
        self.text(r.x, y, &s[..n], font, color);
        self.text(r.x + font.width(&s[..n]), y, "…", font, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use type_metrics::EXTRA;

    #[test]
    fn atlas_metadata_and_fitting_are_consistent() {
        assert_eq!(EXTRA.chars().count() + 191, COUNT);
        for ch in (32..=255).filter_map(char::from_u32).chain(EXTRA.chars()) {
            let g = Font::Code.glyph(ch);
            assert!(g.offset + (g.width * g.height) as usize <= ATLAS.len());
        }
        assert_eq!(Font::Body.fit("café", Font::Body.width("caf")), 3);
    }
}
