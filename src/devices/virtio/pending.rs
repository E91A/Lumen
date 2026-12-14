#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCompletion;

pub struct Pending<const N: usize> {
    occupied: u64,
    lengths: [u8; N],
    writable: [u32; N],
    offered: u16,
    returned: u16,
}

impl<const N: usize> Pending<N> {
    pub fn new() -> Option<Self> {
        (N.is_power_of_two() && (2..=64).contains(&N)).then_some(Self {
            occupied: 0,
            lengths: [0; N],
            writable: [0; N],
            offered: 0,
            returned: 0,
        })
    }

    fn mask(head: usize, count: usize) -> Option<u64> {
        if count == 0 || head.checked_add(count)? > N {
            return None;
        }
        Some((u64::MAX >> (64 - count)) << head)
    }

    pub fn free(&self, id: usize) -> bool {
        id < N && self.occupied & (1u64 << id) == 0
    }

    pub fn reserve(&mut self, head: usize, count: usize, writable: u32) -> Option<(usize, u16)> {
        let bits = Self::mask(head, count)?;
        if self.occupied & bits != 0 {
            return None;
        }
        self.occupied |= bits;
        self.lengths[head] = count as u8;
        self.writable[head] = writable;
        let slot = usize::from(self.offered) % N;
        self.offered = self.offered.wrapping_add(1);
        Some((slot, self.offered))
    }

    pub fn next_slot(&self, used: u16) -> Result<Option<usize>, InvalidCompletion> {
        let completed = used.wrapping_sub(self.returned);
        if completed > self.offered.wrapping_sub(self.returned) {
            return Err(InvalidCompletion);
        }
        Ok((completed != 0).then_some(usize::from(self.returned) % N))
    }

    pub fn complete(&mut self, id: u32, len: u32) -> Result<(usize, usize), InvalidCompletion> {
        let head = id as usize;
        if head >= N || len > self.writable[head] {
            return Err(InvalidCompletion);
        }
        let bits = Self::mask(head, self.lengths[head] as usize).ok_or(InvalidCompletion)?;
        self.occupied &= !bits;
        self.lengths[head] = 0;
        self.writable[head] = 0;
        self.returned = self.returned.wrapping_add(1);
        Ok((head, len as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_indices_without_releasing_another_request() {
        let mut q = Pending::<8>::new().unwrap();
        assert_eq!(q.reserve(1, 3, 128), Some((0, 1)));
        assert!(q.reserve(0, 2, 4).is_none());
        assert!(q.reserve(6, 3, 4).is_none());
        assert!(q.reserve(8, 1, 4).is_none());
        assert!(q.reserve(5, 0, 4).is_none());
        assert_eq!(q.reserve(6, 1, 0), Some((1, 2)));
        assert_eq!(q.next_slot(0), Ok(None));
        assert_eq!(q.next_slot(3), Err(InvalidCompletion));
        assert_eq!(q.next_slot(2), Ok(Some(0)));
        for (id, len) in [(2, 0), (0, 0), (8, 1), (u32::MAX, 0), (1, 129), (6, 1)] {
            assert_eq!(q.complete(id, len), Err(InvalidCompletion));
        }
        assert_eq!(q.complete(6, 0), Ok((6, 0)));
        assert!(q.complete(6, 0).is_err());
        assert!(q.free(6) && !q.free(2));
        assert_eq!(q.complete(1, 128), Ok((1, 128)));
        assert!((0..8).all(|i| q.free(i)));
    }

    #[test]
    fn wraps_both_ring_indices_and_handles_maximum_chains() {
        assert!(Pending::<0>::new().is_none());
        assert!(Pending::<6>::new().is_none());
        assert!(Pending::<128>::new().is_none());
        let mut q = Pending::<64>::new().unwrap();
        for index in 0..65540usize {
            let next = (index + 1) as u16;
            assert_eq!(q.reserve(0, 64, 5), Some((index % 64, next)));
            assert!(!q.free(63));
            assert_eq!(q.next_slot(next), Ok(Some(index % 64)));
            assert_eq!(q.complete(0, 5), Ok((0, 5)));
        }
    }
}
