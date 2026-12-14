const WIDTHS: &[u8; 6300] = include_bytes!(concat!(env!("OUT_DIR"), "/advances.bin"));
#[path = "../../../../src/ui/type_metrics.rs"]
mod type_metrics;
use type_metrics::Face;
const SIZES: [i32; 15] = [11, 12, 12, 13, 13, 14, 14, 15, 16, 18, 22, 28, 36, 14, 13];

pub fn size(font: u8) -> i32 {
    SIZES[usize::from(font.min(14))]
}

pub fn advance(font: u8, c: char) -> i32 {
    let id = match type_metrics::face(c, size(font)) {
        Face::Primary(id) => id,
        Face::Extended { advance, index } | Face::Bitmap { advance, index } => {
            debug_assert!(index < 65536);
            return advance;
        }
    };
    let i = (usize::from(font.min(14)) * 210 + id) * 2;
    i32::from(u16::from_le_bytes([WIDTHS[i], WIDTHS[i + 1]]))
}
