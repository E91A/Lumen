use crate::hal::io;
use lumen::transport::header;
const BASE: u16 = 0x2f8;
const STATUS: u16 = BASE + 5;

pub fn attach() -> bool {
    if io::read(STATUS) == 0xff {
        return false;
    }
    io::write(BASE + 1, 0);
    io::write(BASE + 3, 0x80);
    io::write(BASE, 1);
    io::write(BASE + 1, 0);
    io::write(BASE + 3, 3);
    io::write(BASE + 2, 0xc7);
    io::write(BASE + 4, 3);
    true
}

pub fn send(serial: u32, message: &str) -> bool {
    for byte in header(serial, message.len())
        .into_iter()
        .chain(message.bytes())
    {
        if !(0..4096).any(|_| io::read(STATUS) & 0x20 != 0) {
            return false;
        }
        io::write(BASE, byte);
    }
    true
}

pub fn read() -> Option<u8> {
    (io::read(STATUS) & 1 != 0).then(|| io::read(BASE))
}
