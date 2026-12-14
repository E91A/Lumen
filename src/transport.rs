pub mod ethernet;
pub const MAGIC: [u8; 4] = *b"LMW1";
pub const MAX_PAGE: usize = 12288;
pub const MAX_REQUEST: usize = 512;
pub const HEADER: usize = 10;

pub fn header(serial: u32, length: usize) -> [u8; HEADER] {
    let mut bytes = [0; HEADER];
    bytes[..4].copy_from_slice(&MAGIC);
    bytes[4..8].copy_from_slice(&serial.to_le_bytes());
    bytes[8..].copy_from_slice(&(length as u16).to_le_bytes());
    bytes
}

pub struct Decoder {
    header: [u8; HEADER],
    data: [u8; MAX_PAGE],
    used: usize,
    length: usize,
    serial: u32,
}

impl Default for Decoder {
    fn default() -> Self {
        Self {
            header: [0; HEADER],
            data: [0; MAX_PAGE],
            used: 0,
            length: 0,
            serial: 0,
        }
    }
}

impl Decoder {
    pub fn reset(&mut self) {
        self.used = 0;
        self.length = 0;
    }

    pub fn feed(&mut self, b: u8) -> Option<u32> {
        if self.used < HEADER {
            if self.used < MAGIC.len() && b != MAGIC[self.used] {
                self.used = usize::from(b == MAGIC[0]);
                self.header[0] = MAGIC[0];
                return None;
            }
            self.header[self.used] = b;
            self.used += 1;
            if self.used == HEADER {
                self.serial = u32::from_le_bytes(self.header[4..8].try_into().unwrap());
                self.length = u16::from_le_bytes([self.header[8], self.header[9]]) as usize;
                if !(1..=MAX_PAGE).contains(&self.length) {
                    self.reset();
                }
            }
            return None;
        }
        let offset = self.used - HEADER;
        self.data[offset] = b;
        self.used += 1;
        if offset + 1 == self.length {
            self.used = 0;
            return Some(self.serial);
        }
        None
    }

    pub fn body(&self) -> Option<&str> {
        let s = core::str::from_utf8(&self.data[..self.length]).ok()?;
        s.chars()
            .all(|c| matches!(c, '\n' | '\t') || !c.is_control())
            .then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_recovers_from_noise_rejects_bad_utf8_and_limits_length() {
        let mut d = Decoder::default();
        for b in [0, 1, 2, b'L']
            .into_iter()
            .chain(header(1, MAX_PAGE + 1))
            .chain(header(3, 1))
        {
            assert_eq!(d.feed(b), None);
        }
        assert_eq!(d.feed(255), Some(3));
        assert!(d.body().is_none());
        for b in header(5, 2) {
            d.feed(b);
        }
        assert_eq!(d.feed(b'O'), None);
        assert_eq!(d.feed(b'K'), Some(5));
        assert_eq!(d.body(), Some("OK"));
    }
}
