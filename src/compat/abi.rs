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

    pub(super) fn allowed(self, base: u64) -> bool {
        let low = (0x10000..=0x0400_0000 - SIZE as u64).contains(&base);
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
