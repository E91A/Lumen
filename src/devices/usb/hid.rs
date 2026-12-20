use crate::input::{self, Key, Motion, Stroke};

#[derive(Default)]
pub struct Keyboard {
    decoder: input::Keyboard,
    previous: [u8; 8],
    repeat: Option<(u8, u64)>,
}

impl Keyboard {
    pub fn report(&mut self, bytes: &[u8], french: bool, ms: u64, mut emit: impl FnMut(Stroke)) {
        let Ok(report) = <&[u8; 8]>::try_from(bytes) else {
            return;
        };
        let keys = &report[2..];
        if keys.iter().any(|key| matches!(key, 1..=3)) {
            self.repeat = None;
            return;
        }
        self.decoder.french = french;
        for (i, scan) in [0x1d, 0x2a, 0x38, 0xe05b, 0xe01d, 0x36, 0xe038, 0xe05c]
            .into_iter()
            .enumerate()
        {
            let bit = 1 << i;
            if (report[0] ^ self.previous[0]) & bit != 0 {
                if let Some(stroke) = feed(&mut self.decoder, scan, report[0] & bit == 0) {
                    emit(stroke);
                }
            }
        }
        if self.repeat.is_some_and(|(key, _)| !keys.contains(&key)) {
            self.repeat = None;
        }
        for &key in &self.previous[2..] {
            if key != 0 && !keys.contains(&key) {
                if let Some(code) = scan(key) {
                    feed(&mut self.decoder, code, true);
                }
            }
        }
        for (index, &key) in keys.iter().enumerate() {
            if key == 0 || self.previous[2..].contains(&key) || keys[..index].contains(&key) {
                continue;
            }
            if let Some(stroke) = scan(key).and_then(|code| feed(&mut self.decoder, code, false)) {
                if !stroke.ctrl
                    && !stroke.alt
                    && matches!(
                        stroke.key,
                        Key::Char(_)
                            | Key::Backspace
                            | Key::Left
                            | Key::Right
                            | Key::Up
                            | Key::Down
                            | Key::Delete
                    )
                {
                    self.repeat = Some((key, ms.saturating_add(460)));
                }
                emit(stroke);
            }
        }
        self.previous = *report;
    }

    pub fn repeat(&mut self, ms: u64, french: bool) -> Option<Stroke> {
        let (key, due) = self.repeat?;
        if ms < due {
            return None;
        }
        self.decoder.french = french;
        self.repeat = Some((key, ms.saturating_add(40)));
        let stroke = feed(&mut self.decoder, scan(key)?, false)?;
        (!stroke.ctrl && !stroke.alt).then_some(stroke)
    }
}

fn feed(keyboard: &mut input::Keyboard, scan: u16, release: bool) -> Option<Stroke> {
    if scan > 255 {
        keyboard.feed(0xe0);
    }
    keyboard.feed(scan as u8 | if release { 128 } else { 0 })
}

fn scan(usage: u8) -> Option<u16> {
    const LETTERS: [u16; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    Some(match usage {
        4..=29 => LETTERS[usize::from(usage - 4)],
        30..=39 => u16::from(usage - 28),
        40 => 28,
        41 => 1,
        42 => 14,
        43 => 15,
        44 => 57,
        45 => 12,
        46 => 13,
        47 => 26,
        48 => 27,
        49 | 50 => 43,
        51 => 39,
        52 => 40,
        53 => 41,
        54 => 51,
        55 => 52,
        56 => 53,
        57 => 58,
        58..=67 => u16::from(usage + 1),
        68 => 87,
        69 => 88,
        74 => 0xe047,
        75 => 0xe049,
        76 => 0xe053,
        77 => 0xe04f,
        78 => 0xe051,
        79 => 0xe04d,
        80 => 0xe04b,
        81 => 0xe050,
        82 => 0xe048,
        84 => 0xe035,
        88 => 0xe01c,
        100 => 86,
        _ => return None,
    })
}

pub fn mouse(bytes: &[u8]) -> Option<Motion> {
    if bytes.len() < 3 {
        return None;
    }
    Some(Motion {
        dx: i32::from(bytes[1] as i8),
        dy: i32::from(bytes[2] as i8),
        wheel: bytes.get(3).map_or(0, |v| i32::from(*v as i8)),
        left: bytes[0] & 1 != 0,
        right: bytes[0] & 2 != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn modifier_releases_layout_rollover_and_repeat() {
        let mut keys = Keyboard::default();
        let mut events = Vec::new();
        for r in [
            [1, 0, 8, 0, 0, 0, 0, 0],
            [1, 0, 8, 0, 0, 0, 0, 0],
            [0; 8],
            [2, 0, 4, 0, 0, 0, 0, 0],
            [0; 8],
            [0, 0, 4, 4, 0, 0, 0, 0],
        ] {
            keys.report(&r, true, 10, |stroke| events.push(stroke));
        }
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].key, Key::Char('e'));
        assert!(events[0].ctrl);
        assert_eq!(events[1].key, Key::Char('Q'));
        assert_eq!(events[2].key, Key::Char('q'));
        assert!(keys.repeat(460, true).is_none());
        assert_eq!(events[1].press.scan, 30);
        assert!(!events[2].press.repeat);
        let mut held = events[2];
        held.press.repeat = true;
        assert_eq!(keys.repeat(500, true), Some(held));
        keys.report(&[1; 8], true, 550, |_| panic!());
        assert!(keys.repeat(700, true).is_none());
    }

    #[test]
    fn boot_mouse_moves_in_screen_coordinates() {
        assert_eq!(
            mouse(&[3, 255, 124, 255]),
            Some(Motion {
                dx: -1,
                dy: 124,
                wheel: -1,
                left: true,
                right: true
            })
        );
        assert_eq!(mouse(&[1, 2]), None);
    }
}
