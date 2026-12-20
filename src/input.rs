#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Escape,
    Delete,
    Tab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
    Super,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyPress {
    pub scan: u8,
    pub repeat: bool,
    pub caps_lock: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub press: KeyPress,
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Default)]
pub struct Keyboard {
    shifts: u8,
    controls: u8,
    alts: u8,
    caps: bool,
    held: [u64; 4],
    extended: bool,
    paused: u8,
    pub french: bool,
}

impl Keyboard {
    pub fn feed(&mut self, byte: u8) -> Option<Stroke> {
        if self.paused > 0 {
            self.paused -= 1;
            return None;
        }
        if byte == 0xe1 {
            self.paused = 5;
            return None;
        }
        if byte == 0xe0 {
            self.extended = true;
            return None;
        }
        let extended = core::mem::take(&mut self.extended);
        let release = byte & 0x80 != 0;
        let code = byte & 0x7f;
        let scan = code | (u8::from(extended) << 7);
        let held = &mut self.held[usize::from(scan >> 6)];
        let mask = 1u64 << (scan & 63);
        let repeat = *held & mask != 0;
        if release {
            *held &= !mask;
        } else {
            *held |= mask;
        }
        let bit = if extended { 2 } else { 1 };
        let set = |flags: &mut u8, b: u8| if release { *flags &= !b } else { *flags |= b };
        match code {
            0x2a | 0x36 if !extended => {
                set(&mut self.shifts, if code == 0x2a { 1 } else { 2 });
                return None;
            }
            0x1d => {
                set(&mut self.controls, bit);
                return None;
            }
            0x38 => {
                set(&mut self.alts, bit);
                return None;
            }
            0x3a if !extended && !release && !repeat => {
                self.caps = !self.caps;
                return None;
            }
            _ => (),
        }
        if release {
            return None;
        }
        let shift = self.shifts != 0;
        let key = match code {
            1 => Key::Escape,
            14 => Key::Backspace,
            15 => Key::Tab,
            28 => Key::Enter,
            0x3b..=0x44 => Key::Function(code - 0x3a),
            0x57 | 0x58 => Key::Function(code - 0x4c),
            0x5b | 0x5c if extended => Key::Super,
            0x47 => Key::Home,
            0x48 => Key::Up,
            0x49 => Key::PageUp,
            0x4b => Key::Left,
            0x4d => Key::Right,
            0x4f => Key::End,
            0x50 => Key::Down,
            0x51 => Key::PageDown,
            0x53 => Key::Delete,
            0x35 if extended => Key::Char('/'),
            0x39 => Key::Char(' '),
            _ if !extended => {
                let (lower, upper, index) = match (self.french, code) {
                    (false, 2..=13) => ("1234567890-=", "!@#$%^&*()_+", code - 2),
                    (false, 16..=27) => ("qwertyuiop[]", "QWERTYUIOP{}", code - 16),
                    (false, 30..=41) => ("asdfghjkl;'§", "ASDFGHJKL:~§", code - 30),
                    (false, 43..=53) => ("\\zxcvbnm,./", "|ZXCVBNM<>?", code - 43),
                    (true, 2..=13) => ("&é\"'(-è_çà)=", "1234567890°+", code - 2),
                    (true, 16..=27) => ("azertyuiop^$", "AZERTYUIOP¨£", code - 16),
                    (true, 30..=41) => ("qsdfghjklmù²", "QSDFGHJKLM%²", code - 30),
                    (true, 43..=53) => ("*wxcvbn,;:!", "µWXCVBN?./§", code - 43),
                    (true, 86) => ("<", ">", 0),
                    _ => return None,
                };
                let base = lower.chars().nth(index as usize)?;
                let shifted = upper.chars().nth(index as usize)?;
                let ch = if !self.french && code == 40 {
                    if shift {
                        '"'
                    } else {
                        '\''
                    }
                } else if !self.french && code == 41 {
                    if shift {
                        '~'
                    } else {
                        char::from(96)
                    }
                } else if shift ^ (base.is_ascii_alphabetic() && self.caps) {
                    shifted
                } else {
                    base
                };
                Key::Char(ch)
            }
            _ => return None,
        };
        Some(Stroke {
            press: KeyPress {
                scan,
                repeat,
                caps_lock: self.caps,
            },
            key,
            ctrl: self.controls != 0,
            alt: self.alts != 0,
            shift,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub dx: i32,
    pub dy: i32,
    pub wheel: i32,
    pub left: bool,
    pub right: bool,
}

#[derive(Default)]
pub struct Mouse {
    packet: [u8; 4],
    wheel: bool,
    count: usize,
}

impl Mouse {
    pub fn new(wheel: bool) -> Self {
        Self {
            wheel,
            ..Self::default()
        }
    }

    pub fn feed(&mut self, byte: u8) -> Option<Motion> {
        if self.count == 0 && byte & 8 == 0 {
            return None;
        }
        self.packet[self.count] = byte;
        self.count += 1;
        if self.count < 3 + usize::from(self.wheel) {
            return None;
        }
        self.count = 0;
        let [flags, x, y, z] = self.packet;
        if flags & 0xc0 != 0 {
            return None;
        }
        let dx = x as i32 - if flags & 16 != 0 { 256 } else { 0 };
        let dy = y as i32 - if flags & 32 != 0 { 256 } else { 0 };
        Some(Motion {
            dx,
            dy: -dy,
            wheel: z as i8 as i32,
            left: flags & 1 != 0,
            right: flags & 2 != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_and_extended_releases_do_not_stick() {
        let mut k = Keyboard::default();
        for b in [42, 54, 170] {
            assert!(k.feed(b).is_none());
        }
        assert_eq!(k.feed(30).unwrap().key, Key::Char('A'));
        k.feed(182);
        k.feed(224);
        k.feed(29);
        assert!(k.feed(20).unwrap().ctrl);
        k.feed(224);
        k.feed(157);
        assert_eq!(
            k.feed(30),
            Some(Stroke {
                press: KeyPress {
                    scan: 30,
                    repeat: true,
                    caps_lock: false
                },
                key: Key::Char('a'),
                ctrl: false,
                shift: false,
                alt: false
            })
        );
        k.french = true;
        assert_eq!(k.feed(30).unwrap().key, Key::Char('q'));
    }

    #[test]
    fn repeats_follow_physical_keys_across_layouts_and_extended_releases() {
        let mut keys = Keyboard::default();
        keys.feed(58);
        keys.feed(58);
        let letter = keys.feed(30).unwrap();
        assert_eq!(letter.key, Key::Char('A'));
        assert!(letter.press.caps_lock);
        assert!(!letter.press.repeat);
        assert!(keys.feed(30).unwrap().press.repeat);
        keys.feed(30 | 128);
        keys.french = true;
        let other = keys.feed(30).unwrap();
        assert_eq!(other.press, letter.press);
        assert_eq!(other.key, Key::Char('Q'));
        assert!(!keys.feed(28).unwrap().press.repeat);
        keys.feed(224);
        let numpad = keys.feed(28).unwrap();
        assert_eq!(numpad.press.scan, 156);
        assert!(!numpad.press.repeat);
        keys.feed(224);
        keys.feed(156);
        assert!(keys.feed(28).unwrap().press.repeat);
        keys.feed(224);
        assert!(!keys.feed(28).unwrap().press.repeat);
        keys.feed(58 | 128);
        keys.feed(58);
        assert!(!keys.feed(31).unwrap().press.caps_lock);
    }

    #[test]
    fn wheel_does_not_desynchronize_motion() {
        let mut mouse = Mouse::new(true);
        for b in [8, 0, 0] {
            assert!(mouse.feed(b).is_none());
        }
        assert_eq!(mouse.feed(255).unwrap().wheel, -1);
        for b in [8, 20, 10] {
            assert!(mouse.feed(b).is_none());
        }
        assert_eq!(mouse.feed(0).unwrap().dx, 20);
    }

    #[test]
    fn sign_extension_and_resynchronization() {
        let mut m = Mouse::default();
        for b in [3, 0, 25, 253] {
            assert!(m.feed(b).is_none());
        }
        assert_eq!(
            m.feed(130),
            Some(Motion {
                dx: -3,
                dy: -130,
                wheel: 0,
                left: true,
                right: false
            })
        );
    }
}
