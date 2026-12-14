use super::{header, Decoder, HEADER, MAGIC, MAX_PAGE, MAX_REQUEST};

pub const GUEST: [u8; 6] = [0x02, 0x4c, 0x55, 0x4d, 0x45, 1];
const GATEWAY: [u8; 6] = [0x02, 0x4c, 0x55, 0x4d, 0x45, 2];
const PROTOCOL: [u8; 2] = [0x88, 0xb5];
pub const FRAME: usize = 1514;
const DATA: usize = 14 + HEADER + 2;
const FRAGMENT: usize = 1400;

pub fn request(serial: u32, body: &[u8], packet: &mut [u8; FRAME]) -> Option<usize> {
    if !(1..=MAX_REQUEST).contains(&body.len()) {
        return None;
    }
    let size = (DATA + body.len()).max(60);
    packet[..6].copy_from_slice(&GATEWAY);
    packet[6..12].copy_from_slice(&GUEST);
    packet[12..14].copy_from_slice(&PROTOCOL);
    packet[14..24].copy_from_slice(&header(serial, body.len()));
    packet[24..26].fill(0);
    packet[DATA..DATA + body.len()].copy_from_slice(body);
    packet[DATA + body.len()..size].fill(0);
    Some(size)
}

impl Decoder {
    pub fn packet(&mut self, expected: u32, frame: &[u8]) -> bool {
        if !(DATA..=FRAME).contains(&frame.len())
            || frame[..6] != GUEST
            || frame[6..12] != GATEWAY
            || frame[12..14] != PROTOCOL
            || frame[14..18] != MAGIC
        {
            return false;
        }
        let serial = u32::from_le_bytes(frame[18..22].try_into().unwrap());
        let total = u16::from_le_bytes([frame[22], frame[23]]) as usize;
        let offset = u16::from_le_bytes([frame[24], frame[25]]) as usize;
        if serial != expected || !(1..=MAX_PAGE).contains(&total) || offset >= total {
            return false;
        }
        let count = (total - offset).min(FRAGMENT);
        if frame.len() != (DATA + count).max(60) || !offset.is_multiple_of(FRAGMENT) {
            return false;
        }
        if offset == 0 {
            self.serial = serial;
            self.length = total;
            self.used = 0;
        } else if serial != self.serial || total != self.length || offset != self.used {
            return false;
        }
        self.data[offset..offset + count].copy_from_slice(&frame[DATA..DATA + count]);
        self.used += count;
        if self.used == self.length {
            self.used = 0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(serial: u32, total: usize, offset: usize) -> std::vec::Vec<u8> {
        let mut frame = std::vec![0;(DATA+FRAGMENT.min(total-offset)).max(60)];
        frame[..6].copy_from_slice(&GUEST);
        frame[6..12].copy_from_slice(&GATEWAY);
        frame[12..14].copy_from_slice(&PROTOCOL);
        frame[14..24].copy_from_slice(&header(serial, total));
        frame[24..26].copy_from_slice(&(offset as u16).to_le_bytes());
        frame[DATA..DATA + FRAGMENT.min(total - offset)].fill(b'X');
        frame
    }

    #[test]
    fn bounded_ethernet_reassembly() {
        let mut d = Decoder::default();
        for len in [1, 34, 35, 1400, 1401, 2800, MAX_PAGE] {
            for offset in (0..len).step_by(FRAGMENT) {
                let frame = response(77, len, offset);
                assert_eq!(d.packet(77, &frame), offset + FRAGMENT >= len);
            }
            assert_eq!(d.body().unwrap().len(), len);
        }
    }

    #[test]
    fn reject_other_destinations_stale_incomplete_and_out_of_sequence() {
        let mut d = Decoder::default();
        let valid = response(99, 28, 0);
        for i in 0..valid.len() {
            assert!(!d.packet(99, &valid[..i]));
        }
        for pos in 0..22 {
            let mut altered = valid.clone();
            altered[pos] ^= 1;
            assert!(!d.packet(99, &altered));
        }
        assert!(!d.packet(99, &response(98, 8, 0)));
        assert!(!d.packet(99, &response(99, MAX_PAGE + 1, 0)));
        assert!(!d.packet(99, &response(99, 1500, 1400)));
        assert!(!d.packet(99, &response(99, 2801, 0)));
        assert!(!d.packet(99, &response(99, 2801, 2800)));
        assert!(!d.packet(99, &response(99, 2800, 1400)));
        assert!(d.packet(99, &valid));
        assert_eq!(d.body().unwrap().len(), 28);
    }

    #[test]
    fn tx_padding_cannot_leak_previous_message() {
        let mut packet = [0xff; FRAME];
        assert_eq!(request(1, b"ON", &mut packet), Some(60));
        assert_eq!(&packet[..6], &GATEWAY);
        assert!(packet[DATA + 2..60].iter().all(|b| *b == 0));
        assert_eq!(request(1, &[0; MAX_REQUEST + 1], &mut packet), None);
    }
}
