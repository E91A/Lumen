use super::memory::{Space, SIZE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Abi {
    X86,
    #[default]
    X64,
}

impl Abi {
    pub fn width(self) -> usize {
        match self {
            Self::X86 => 4,
            Self::X64 => 8,
        }
    }

    pub fn allowed(self, base: u64) -> bool {
        let low = (0x10000..=0x8000_0000 - SIZE as u64).contains(&base);
        let high = self == Self::X64 && (1 << 32..=(1 << 39) - SIZE as u64).contains(&base);
        (low || high) && base & 0xffff == 0
    }

    pub(super) fn slide(self, base: u64, requested: u16) -> u64 {
        let amount = if base < 1 << 32 {
            requested % 512
        } else {
            requested
        };
        let delta = u64::from(amount) << 16;
        if self.allowed(base + delta) {
            delta
        } else {
            0
        }
    }

    pub(super) fn pointer(self, mem: &Space<'_>, address: u64) -> Option<u64> {
        match self {
            Self::X86 => mem.read_u32(address).map(u64::from),
            Self::X64 => mem.read_u64(address),
        }
    }

    pub(super) fn put_pointer(self, mem: &mut Space<'_>, offset: usize, value: u64) -> Option<()> {
        if self == Self::X86 && value > u32::MAX as u64 {
            return None;
        }
        mem.initialize(offset, &value.to_le_bytes()[..self.width()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_entire_aligned_process_below_the_32_bit_boundary() {
        let last = 0x8000_0000 - SIZE as u64;
        for abi in [Abi::X86, Abi::X64] {
            for base in [0x10000, 0x400000, 0x1000_0000, 0x3fff_0000, last] {
                assert!(abi.allowed(base));
                assert!(abi.allowed(base + abi.slide(base, 5123)));
            }
            assert_eq!(abi.slide(last, 4), 0);
            for base in [
                0,
                0xffff,
                0x10001,
                last + 65536,
                0x8000_0000,
                0xffff_0000,
                u64::MAX,
            ] {
                assert!(!abi.allowed(base));
            }
        }
        assert!(!Abi::X86.allowed(1 << 32));
        assert!(Abi::X64.allowed(1 << 32));
        assert!(Abi::X64.allowed((1 << 39) - SIZE as u64));
        assert!(!Abi::X64.allowed(1 << 39));
    }
}
