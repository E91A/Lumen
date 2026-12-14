use crate::compat::{abi::Abi, memory::Space};

const PRECISION: u32 = 0x30000;
const ROUNDING: u32 = 0x300;
const INVALID: u64 = 22;
const PC53: u32 = 0x10000;
const PC24: u32 = 0x20000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    abi: Abi,
    result: u64,
    new: u32,
    mask: u32,
}

impl Request {
    pub(super) fn new(abi: Abi, result: u64, new: u32, mask: u32) -> Self {
        Self {
            abi,
            result,
            new,
            mask,
        }
    }

    pub fn apply(self, mem: &mut Space<'_>, state: &mut [u8; 512]) -> u64 {
        let mut fpu = u16::from_le_bytes([state[0], state[1]]);
        let mut sse = u32::from_le_bytes([state[24], state[25], state[26], state[27]]);
        if self.mask & !(ROUNDING | PRECISION) != 0 {
            return INVALID;
        }
        if self.mask & PRECISION != 0 {
            if self.abi != Abi::X86 || self.mask & PRECISION != PRECISION {
                return INVALID;
            }
            let precision = match self.new & PRECISION {
                0 => 3,
                PC53 => 2,
                PC24 => 0,
                _ => return INVALID,
            };
            fpu = (fpu & !0x300) | (precision << 8);
        }
        let rounding = self.mask & ROUNDING;
        sse = (sse & !(rounding << 5)) | ((self.new & rounding) << 5);
        if self.abi == Abi::X86 {
            fpu = (fpu & !((rounding as u16) << 2)) | (((self.new & rounding) as u16) << 2);
        }
        let mut value = (sse >> 5) & ROUNDING;
        let exceptions = if self.abi == Abi::X86 {
            value = (u32::from(fpu) >> 2) & ROUNDING;
            value |= match (fpu >> 8) & 3 {
                0 => PC24,
                2 => PC53,
                _ => 0,
            };
            u32::from(fpu)
        } else {
            sse >> 7
        };
        for (i, bit) in [0x10, 0x80000, 8, 4, 2, 1].into_iter().enumerate() {
            if exceptions & (1 << i) != 0 {
                value |= bit;
            }
        }
        if self.result != 0 && mem.write(self.result, &value.to_le_bytes()).is_none() {
            return INVALID;
        }
        state[0..2].copy_from_slice(&fpu.to_le_bytes());
        state[24..28].copy_from_slice(&sse.to_le_bytes());
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, PAGE, SIZE};
    use std::vec;

    #[test]
    fn only_mutates_legal_fields_of_the_selected_frame() {
        let mut storage = vec![0; SIZE];
        let mut mem = Space::new(&mut storage);
        mem.reset(0x400000);
        assert!(mem.map(0, PAGE, Access::Data));
        let p = mem.base();
        let mut context = [0; 512];
        context[..2].copy_from_slice(&0x037fu16.to_le_bytes());
        context[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
        let original = context;
        assert_eq!(
            Request::new(Abi::X64, p, PC53, PRECISION).apply(&mut mem, &mut context),
            INVALID
        );
        assert_eq!(
            Request::new(Abi::X86, u64::MAX, PC53, PRECISION).apply(&mut mem, &mut context),
            INVALID
        );
        assert_eq!(context, original);
        assert_eq!(
            Request::new(Abi::X86, p, PC53, PRECISION).apply(&mut mem, &mut context),
            0
        );
        assert_eq!(mem.read_u32(p), Some(0x9001f));
        let mut expected = original;
        expected[1] = 2;
        assert_eq!(context, expected);
        assert_eq!(
            Request::new(Abi::X86, p, 0x100, ROUNDING).apply(&mut mem, &mut context),
            0
        );
        assert_eq!(mem.read_u32(p), Some(0x9011f));
        assert_eq!(context[1], 6);
        assert_eq!(context[25], 0x3f);
        let valid = context;
        assert_eq!(
            Request::new(Abi::X86, 0, u32::MAX, u32::MAX).apply(&mut mem, &mut context),
            INVALID
        );
        assert_eq!(context, valid);
    }
}
