use super::{Result, WinError};

const SLOTS: usize = 64;
pub(super) struct ThreadValues {
    live: u64,
    values: [u64; SLOTS],
}
impl Default for ThreadValues {
    fn default() -> Self {
        Self {
            live: 0,
            values: [0; SLOTS],
        }
    }
}
impl ThreadValues {
    pub fn allocate(&mut self) -> u64 {
        let slot = self.live.trailing_ones();
        if slot == SLOTS as u32 {
            return u32::MAX as u64;
        }
        self.live |= 1u64 << slot;
        self.values[slot as usize] = 0;
        u64::from(slot)
    }

    fn checked(&self, index: u64) -> Result<usize> {
        let i = index as u32 as usize;
        if i >= SLOTS || self.live & (1u64 << i) == 0 {
            return Err(WinError::Parameter);
        }
        Ok(i)
    }

    pub fn free(&mut self, index: u64) -> Result<u64> {
        let i = self.checked(index)?;
        self.live &= !(1u64 << i);
        self.values[i] = 0;
        Ok(1)
    }

    pub fn set(&mut self, index: u64, value: u64) -> Result<u64> {
        self.values[self.checked(index)?] = value;
        Ok(1)
    }

    pub fn get(&self, index: u64) -> Result<u64> {
        Ok(self.values[self.checked(index)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_isolated_and_reuse_starts_at_null() {
        let mut a = ThreadValues::default();
        for n in 0..SLOTS as u64 {
            assert_eq!(a.allocate(), n);
            assert_eq!(a.set(n, n + 1), Ok(1));
        }
        assert_eq!(a.allocate(), u32::MAX as u64);
        assert!(a.get(u64::MAX).is_err());
        assert_eq!(a.free(63), Ok(1));
        assert!(a.get(63).is_err());
        assert_eq!(a.allocate(), 63);
        assert_eq!(a.get(63), Ok(0));
        assert_eq!(a.get(62), Ok(63));
        assert!(ThreadValues::default().get(62).is_err());
    }
}
