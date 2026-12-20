pub const EXTRA: &str = "…→←↑↓×÷−·—–‘’“”•✓⌘↵";
const EXTENDED: &[u8; 3072] = include_bytes!("../../assets/generated/metrics.bin");
const WIDE: &[u8; 7104] = include_bytes!("../../assets/generated/widths.bin");

pub enum Face {
    Primary(usize),
    Extended { index: usize, advance: i32 },
    Bitmap { index: usize, advance: i32 },
}

fn supplemental(code: usize) -> Option<usize> {
    Some(match code {
        0x100..0x250 => code - 0x100,
        0x370..0x500 => 0x150 + code - 0x370,
        0x1e00..0x2070 => 0x2e0 + code - 0x1e00,
        0x20a0..0x2150 => 0x550 + code - 0x20a0,
        _ => return None,
    })
}

pub fn scale(value: i32, size: i32) -> i32 {
    (value * size + value.signum() * 7) / 14
}

#[inline]
pub fn spaced(advance: i32, quarters: i8) -> i32 {
    (advance + i32::from(quarters) * 16).max(64)
}

pub fn face(ch: char, size: i32) -> Face {
    let code = ch as usize;
    match code {
        32..=126 => return Face::Primary(code - 32),
        160..=255 => return Face::Primary(code - 160 + 95),
        0..=255 => return Face::Primary(31),
        _ => (),
    }
    if let Some(i) = EXTRA.chars().position(|v| v == ch) {
        return Face::Primary(i + 191);
    }
    if let Some(index) = supplemental(code) {
        let at = index * 2;
        let width = u16::from_le_bytes([EXTENDED[at], EXTENDED[at + 1]]);
        if width > 0 {
            return Face::Extended {
                index,
                advance: scale(i32::from(width), size),
            };
        }
    }

    let index = match code {
        0x100..0xd800 => code - 0x100,
        0xf900..=0xfffd => code - 0x2200,
        _ => 0xfffd - 0x2200,
    };
    let cell = if WIDE[index / 8] & (1 << (index % 8)) != 0 {
        16
    } else {
        8
    };
    Face::Bitmap {
        index,
        advance: cell * 64 * if size >= 28 { 2 } else { 1 },
    }
}
