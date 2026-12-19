use super::io::{read, write};
use lumen::input::{Keyboard, Mouse};

const STATUS: u16 = 0x64;
const DATA: u16 = 0x60;

fn send(port: u16, byte: u8) -> bool {
    for _ in 0..20000 {
        if read(STATUS) & 2 == 0 {
            write(port, byte);
            return true;
        }
    }
    false
}

fn receive() -> Option<u8> {
    for _ in 0..50000 {
        if read(STATUS) & 1 != 0 {
            return Some(read(DATA));
        }
    }
    None
}

fn command(mouse: bool, byte: u8) -> bool {
    if mouse && !send(STATUS, 0xd4) {
        return false;
    }
    send(DATA, byte) && receive() == Some(0xfa)
}

use super::input::Event;

#[derive(Default)]
pub struct Driver {
    present: bool,
    keyboard: Keyboard,
    mouse: Mouse,
}

impl Driver {
    pub fn init() -> Self {
        if read(STATUS) == 0xff {
            crate::log!("INPUT no PS/2 controller");
            return Self::default();
        }
        send(STATUS, 0xad);
        send(STATUS, 0xa7);
        for _ in 0..64 {
            if read(STATUS) & 1 == 0 {
                break;
            }
            read(DATA);
        }

        send(STATUS, 0x60);
        send(DATA, 0x44);
        send(STATUS, 0xae);
        send(STATUS, 0xa8);
        let kb = command(false, 0xf5)
            && command(false, 0xf0)
            && command(false, 2)
            && command(false, 0xf4);

        let present = command(true, 0xf6);
        let wheel = present
            && [200, 100, 80]
                .iter()
                .all(|&rate| command(true, 0xf3) && command(true, rate))
            && command(true, 0xf2)
            && receive() == Some(3);
        let mouse = present && command(true, 0xf4);
        crate::log!("INPUT keyboard={} mouse={} wheel={}", kb, mouse, wheel);
        Self {
            present: true,
            mouse: Mouse::new(wheel),
            ..Default::default()
        }
    }

    pub fn poll(&mut self, french: bool) -> Option<Event> {
        if !self.present {
            return None;
        }
        self.keyboard.french = french;
        for _ in 0..48 {
            let status = read(STATUS);
            if status == 0xff || status & 1 == 0 {
                break;
            }
            let b = read(DATA);
            if status & 0xc0 != 0 {
                continue;
            }
            if status & 32 != 0 {
                if let Some(m) = self.mouse.feed(b) {
                    return Some(Event::Pointer(m));
                }
            } else if let Some(k) = self.keyboard.feed(b) {
                return Some(Event::Key(k));
            }
        }
        None
    }
}
