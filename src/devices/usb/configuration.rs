#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Speed {
    Full = 1,
    Low = 2,
    High = 3,
    Super = 4,
}

impl Speed {
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Full),
            2 => Some(Self::Low),
            3 => Some(Self::High),
            4 => Some(Self::Super),
            _ => None,
        }
    }

    pub fn initial_packet(self) -> u16 {
        match self {
            Self::Full | Self::Low => 8,
            Self::High => 64,
            Self::Super => 512,
        }
    }

    pub fn control_packet(self, value: u8) -> Option<u16> {
        match (self, value) {
            (Self::Full, 8 | 16 | 32 | 64) | (Self::Low, 8) | (Self::High, 64) => {
                Some(value.into())
            }
            (Self::Super, 9) => Some(512),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub address: u8,
    pub packet: u16,
    pub interval: u8,
}

impl Endpoint {
    pub fn dci(self) -> u8 {
        (self.address & 15) * 2 + (self.address >> 7)
    }

    fn decode(speed: Speed, interrupt: bool, desc: &[u8]) -> Option<Self> {
        if desc.len() < 7 {
            return None;
        }
        let address = desc[2];
        if address & 0x70 != 0 || address & 15 == 0 {
            return None;
        }
        let packet = u16::from_le_bytes([desc[4], desc[5]]);
        let valid = match (interrupt, speed) {
            (true, Speed::Low) => (1..=8).contains(&packet),
            (true, Speed::Full) => (1..=64).contains(&packet),
            (true, Speed::High | Speed::Super) => (1..=1024).contains(&packet),
            (false, Speed::Low) => false,
            (false, Speed::Full) => matches!(packet, 8 | 16 | 32 | 64),
            (false, Speed::High) => packet == 512,
            (false, Speed::Super) => packet == 1024,
        };
        if !valid {
            return None;
        }
        let interval = if interrupt {
            if desc[3] & 3 != 3 || address & 0x80 == 0 || desc[6] == 0 {
                return None;
            }
            match speed {
                Speed::Full | Speed::Low => desc[6].ilog2() as u8 + 3,
                Speed::High | Speed::Super if desc[6] <= 16 => desc[6] - 1,
                _ => return None,
            }
        } else {
            if desc[3] & 3 != 2 {
                return None;
            }
            0
        };
        Some(Self {
            address,
            packet,
            interval,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Keyboard,
    Mouse,
    Storage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interface {
    pub configuration: u8,
    pub number: u8,
    pub kind: Function,
    pub input: Endpoint,
    pub output: Option<Endpoint>,
}

pub const MAX_CONFIGURATION: usize = 1024;

impl Interface {
    pub fn size(header: &[u8]) -> Option<usize> {
        if header.len() < 9 || header[0] != 9 || header[1] != 2 || header[4] == 0 || header[5] == 0
        {
            return None;
        }
        let n = usize::from(u16::from_le_bytes([header[2], header[3]]));
        (9..=MAX_CONFIGURATION).contains(&n).then_some(n)
    }

    pub fn decode(speed: Speed, data: &[u8]) -> Option<Self> {
        if Self::size(data)? != data.len() {
            return None;
        }
        let mut active = None;
        let mut input = None;
        let mut output = None;
        let mut rest = &data[9..];
        while !rest.is_empty() {
            let size = usize::from(*rest.first()?);
            if size < 2 || size > rest.len() {
                return None;
            }
            let (item, next) = rest.split_at(size);
            rest = next;
            match item[1] {
                4 => {
                    if item.len() < 9 {
                        return None;
                    }
                    if active.is_some() {
                        break;
                    }
                    if item[3] != 0 || item[4] == 0 {
                        continue;
                    }
                    let kind = match (item[5], item[6], item[7]) {
                        (3, 1, 1) => Function::Keyboard,
                        (3, 1, 2) => Function::Mouse,
                        (8, 6, 0x50) => Function::Storage,
                        _ => continue,
                    };
                    active = Some((kind, item[2]));
                }
                5 if active.is_some() => {
                    let interrupt = active?.0 != Function::Storage;
                    if interrupt && item.get(2)? & 0x80 == 0 {
                        continue;
                    }
                    let endpoint = Endpoint::decode(speed, interrupt, item)?;
                    let slot = if endpoint.address & 0x80 != 0 {
                        &mut input
                    } else {
                        &mut output
                    };
                    if slot.replace(endpoint).is_some() {
                        return None;
                    }
                }
                _ => (),
            }
        }
        let (kind, number) = active?;
        let input = input?;
        if (kind == Function::Storage) != output.is_some() {
            return None;
        }
        if kind == Function::Keyboard && input.packet < 8
            || kind == Function::Mouse && input.packet < 3
        {
            return None;
        }
        Some(Self {
            configuration: data[5],
            number,
            kind,
            input,
            output,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEYBOARD: [u8; 34] = [
        9, 2, 34, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, 1, 3, 1, 1, 0, 9, 33, 0x11, 1, 0, 1, 34, 63, 0,
        7, 5, 0x81, 3, 8, 0, 10,
    ];

    #[test]
    fn reads_single_boot_interface_and_checks_device_lengths() {
        let interface = Interface::decode(Speed::Full, &KEYBOARD).unwrap();
        assert_eq!(interface.kind, Function::Keyboard);
        assert_eq!(interface.input.dci(), 3);
        assert_eq!(interface.input.interval, 6);
        for n in 0..KEYBOARD.len() {
            assert!(Interface::decode(Speed::Full, &KEYBOARD[..n]).is_none());
        }
        for (i, b) in [
            (0, 0),
            (2, 255),
            (3, 255),
            (5, 0),
            (9, 1),
            (18, 0),
            (27, 255),
            (29, 0x80),
            (29, 1),
            (30, 2),
            (31, 7),
            (32, 8),
            (33, 0),
        ] {
            let mut changed = KEYBOARD;
            changed[i] = b;
            assert!(Interface::decode(Speed::Full, &changed).is_none());
        }
    }

    #[test]
    fn mass_storage_requires_two_valid_bulk_endpoints() {
        let storage = [
            9, 2, 32, 0, 1, 1, 0, 128, 50, 9, 4, 0, 0, 2, 8, 6, 80, 0, 7, 5, 2, 2, 0, 2, 0, 7, 5,
            129, 2, 0, 2, 0,
        ];
        let interface = Interface::decode(Speed::High, &storage).unwrap();
        assert_eq!(interface.input.dci(), 3);
        assert_eq!(interface.output.unwrap().dci(), 4);
        assert!(Interface::decode(Speed::Full, &storage).is_none());
        let mut duplicate = storage;
        duplicate[20] = 0x82;
        assert!(Interface::decode(Speed::High, &duplicate).is_none());
    }
}
