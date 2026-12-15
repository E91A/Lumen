pub mod block;
pub mod gpu;
pub mod net;
mod pending;
use super::pci::VIRTIO_BYTES;
pub use pending::{InvalidCompletion, Pending};

const VENDOR: u8 = 9;

#[derive(Clone, Copy)]
struct Window {
    start: usize,
    end: usize,
}

impl Window {
    fn contains(self, offset: usize, size: usize) -> Option<usize> {
        let at = self.start.checked_add(offset)?;
        (at.checked_add(size)? <= self.end).then_some(at)
    }
}

pub struct Layout {
    pub common: usize,
    notify: Window,
    multiplier: usize,
    settings: Option<Window>,
}

impl Layout {
    pub fn read(bar: u8, mut read: impl FnMut(u8) -> u32) -> Option<Self> {
        if bar > 5 || read(4) & (1 << 20) == 0 {
            return None;
        }
        let mut cursor = read(0x34) as u8;
        let mut visited = 0_u64;
        let mut windows = [None::<Window>; 4];
        let mut multiplier = 0;
        while cursor != 0 {
            if cursor < 0x40 || !cursor.is_multiple_of(4) {
                return None;
            }
            let bit = 1u64 << (cursor / 4);
            if visited & bit != 0 {
                return None;
            }
            visited |= bit;
            let [id, next, len, kind] = read(cursor).to_le_bytes();
            if id == VENDOR && (1..=4).contains(&kind) {
                let required = if kind == 2 { 20 } else { 16 };
                if len < required || usize::from(cursor) + usize::from(len) > 256 {
                    return None;
                }
                if read(cursor + 4) as u8 != bar {
                    return None;
                }
                let start = read(cursor + 8) as usize;
                let bytes = read(cursor + 12) as usize;
                let end = start.checked_add(bytes)?;
                let slot = usize::from(kind) - 1;
                if !start.is_multiple_of(4)
                    || bytes < [56, 2, 1, 1][slot]
                    || end > VIRTIO_BYTES
                    || windows[slot].is_some()
                    || windows
                        .iter()
                        .flatten()
                        .any(|w| start < w.end && w.start < end)
                {
                    return None;
                }
                windows[slot] = Some(Window { start, end });
                if kind == 2 {
                    multiplier = read(cursor + 16) as usize;
                    if multiplier != 0 && (!multiplier.is_power_of_two() || multiplier < 2) {
                        return None;
                    }
                }
            }
            cursor = next;
        }
        Some(Self {
            common: windows[0]?.start,
            notify: windows[1]?,
            multiplier,
            settings: windows[3],
        })
    }

    pub fn doorbell(&self, index: u16) -> Option<usize> {
        self.notify
            .contains(usize::from(index).checked_mul(self.multiplier)?, 2)
    }

    pub fn configuration(&self, length: usize) -> Option<usize> {
        self.settings?.contains(0, length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> [u32; 64] {
        let mut data = [0; 64];
        data[1] = 1 << 20;
        data[0x34 / 4] = 0x40;
        for (cursor, kind, next, start, size) in [
            (0x40, 1, 0x50, 0, 56),
            (0x50, 2, 0x64, 0x3000, 0x1000),
            (0x64, 3, 0x74, 0x1000, 1),
            (0x74, 4, 0, 0x2000, 16),
        ] {
            let i = cursor / 4;
            let len = if kind == 2 { 20 } else { 16 };
            data[i] = u32::from_le_bytes([VENDOR, next, len, kind]);
            data[i + 1] = 4;
            data[i + 2] = start;
            data[i + 3] = size;
        }
        data[0x60 / 4] = 4;
        data
    }

    fn parse(data: &[u32; 64]) -> Option<Layout> {
        Layout::read(4, |r| data[usize::from(r) / 4])
    }

    #[test]
    fn pci_windows_are_bounded_and_disjoint() {
        let mut data = fixture();
        let layout = parse(&data).unwrap();
        assert_eq!(layout.common, 0);
        assert_eq!(layout.doorbell(1023), Some(0x3ffc));
        assert_eq!(layout.doorbell(1024), None);
        assert_eq!(layout.configuration(16), Some(0x2000));
        assert_eq!(layout.configuration(17), None);
        data[0x60 / 4] = 0;
        assert_eq!(parse(&data).unwrap().doorbell(u16::MAX), Some(0x3000));
    }

    #[test]
    fn corrupt_chain_never_leaves_configuration_space() {
        for (offset, invalid) in [
            (4, 0),
            (0x34, 1),
            (0x34, 0x43),
            (0x44, 2),
            (0x4c, 55),
            (0x58, 0),
            (0x58, 0x1000),
            (0x58, 0x3004),
            (0x58, u32::MAX),
            (0x5c, u32::MAX),
            (0x60, 3),
            (0x60, 1),
            (0x74, 0x04104009),
            (0x7c, 0x3ffc),
        ] {
            let mut data = fixture();
            data[offset / 4] = invalid;
            assert!(
                parse(&data).is_none(),
                "register {offset:#x} = {invalid:#x}"
            );
        }
        let mut data = fixture();
        data[0x34 / 4] = 0xfc;
        data[0xfc / 4] = u32::from_le_bytes([9, 0, 20, 2]);
        assert!(parse(&data).is_none());
    }
}
