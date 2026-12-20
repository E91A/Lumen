use super::{Access, Layout, Space, PAGE, THREAD};
use crate::compat::abi::Abi;

impl<'a> Space<'a> {
    pub fn reserve_browser_stack(&mut self) {
        self.stack_floor = super::BROWSER_STACK;
    }

    pub fn stack_start(&self) -> usize {
        self.layout.stack_start()
    }

    fn stack_plan(&self, address: u64) -> Option<Layout> {
        let at = usize::try_from(address.checked_sub(self.base)?).ok()?;
        self.layout.grow_stack(at, self.stack_floor)
    }

    pub fn stack_growth(&self, address: u64) -> Option<usize> {
        let required = self.stack_plan(address)?.required();
        Some(if required <= self.bytes.len() {
            0
        } else {
            required
        })
    }

    pub fn expand_stack(
        &mut self,
        abi: Abi,
        address: u64,
        next: &'a mut [u8],
    ) -> Result<&'a mut [u8], &'a mut [u8]> {
        let Some(plan) = self.stack_plan(address) else {
            return Err(next);
        };
        let old = self.layout.required();
        let size = plan.required();
        let start = plan.stack_start();
        let previous = self.layout.stack_start();
        let added = previous - start;
        let Some(split) = self.layout.offset(previous, &self.shared) else {
            return Err(next);
        };
        let limit = self.at(start);
        let width = abi.width();
        let Some(field) = self.range(self.at(THREAD + 2 * width), width, true) else {
            return Err(next);
        };
        if self.bytes.len() < old
            || size != old + added
            || field.end > split
            || (width == 4 && limit > u64::from(u32::MAX))
            || !(if size > self.bytes.len() {
                next.len() == size
            } else {
                next.is_empty()
            })
        {
            return Err(next);
        }

        let released = if next.is_empty() {
            self.bytes.copy_within(split..old, split + added);
            next
        } else {
            next[..split].copy_from_slice(&self.bytes[..split]);
            next[split + added..size].copy_from_slice(&self.bytes[split..old]);
            core::mem::replace(&mut self.bytes, next)
        };
        self.bytes[split..split + added].fill(0);
        self.bytes[field].copy_from_slice(&limit.to_le_bytes()[..width]);
        self.pages[start / PAGE..previous / PAGE].fill(Access::Data);
        self.layout = plan;
        Ok(released)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{HEAP, HEAP_SIZE, INITIAL_STACK, MIB, SIZE, STACK, WORKING};
    use std::vec;

    fn start(storage: &mut [u8]) -> Space<'_> {
        let mut s = Space::new(storage);
        s.reset(0x400000);
        assert!(s.map(0, PAGE, Access::Code));
        assert!(s.map(THREAD, PAGE, Access::Data));
        s.pack(PAGE).unwrap();
        assert_eq!(s.stack_start(), SIZE - INITIAL_STACK);
        assert!(s.map(s.stack_start(), INITIAL_STACK, Access::Data));
        s
    }

    #[test]
    fn only_the_renderer_can_use_the_extra_stack_and_it_retains_a_guard() {
        let mut work = vec![0; WORKING];
        let mut s = start(&mut work);
        let capacity = s.backing_bytes();
        let beyond = s.at(STACK - 1);
        assert!(s.stack_growth(beyond).is_none());
        s.reserve_browser_stack();
        assert_eq!(s.backing_bytes(), capacity);
        assert_eq!(s.stack_start(), SIZE - INITIAL_STACK);
        let low = super::super::BROWSER_STACK;
        let end = s.at(low);
        assert_eq!(s.stack_growth(beyond), Some(0));
        s.expand_stack(Abi::X64, beyond, &mut []).unwrap();
        assert_eq!(s.stack_start(), STACK - 128 * 1024);
        assert!(s.stack_growth(end - 1).is_none());
        s.expand_stack(Abi::X64, end, &mut []).unwrap();
        assert_eq!(s.stack_start(), low);
        assert_eq!(s.access(low - 1), Access::None);
        assert_eq!(s.access(low), Access::Data);
        assert!(s.read(s.at(HEAP + HEAP_SIZE), 1).is_none());
        s.reset(0x400000);
        s.pack(PAGE).unwrap();
        assert!(s.stack_growth(beyond).is_none());
    }

    #[test]
    fn growth_is_atomic_and_keeps_user_addresses_and_permissions() {
        for abi in [Abi::X86, Abi::X64] {
            let mut work = vec![0x51; WORKING];
            let mut s = start(&mut work);
            assert!(s.extend(8192, &mut []).unwrap().is_empty());
            let high = s.at(SIZE - 18);
            let low = s.at(HEAP + 11);
            s.write(high, b"kept-stack").unwrap();
            s.write(low, b"kept-heap").unwrap();
            let old = s.stack_start();
            let requested = s.at(old - 1);

            assert_eq!(s.stack_growth(requested), Some(0));
            assert!(s.expand_stack(abi, requested, &mut []).unwrap().is_empty());
            assert_eq!(s.stack_start(), SIZE - 2 * INITIAL_STACK);
            assert!(s
                .read(s.at(old - INITIAL_STACK), INITIAL_STACK)
                .unwrap()
                .iter()
                .all(|b| *b == 0));
            assert_eq!(s.read(high, 10).unwrap(), b"kept-stack");
            assert_eq!(s.read(low, 9).unwrap(), b"kept-heap");
            assert!(s.trim().len() > 3 * MIB);
            let full = s.at(STACK);
            let capacity = s.stack_growth(full).unwrap();
            assert!(capacity > 0);
            let mut short = vec![0x38; capacity - PAGE];
            let before = s.stack_start();
            assert!(s
                .expand_stack(abi, full, &mut short)
                .unwrap_err()
                .iter()
                .all(|b| *b == 0x38));
            assert_eq!(s.stack_start(), before);
            assert!(s.read(full, 1).is_none());
            assert!(s.stack_growth(full - 1).is_none());
            assert!(s.stack_growth(s.at(HEAP)).is_none());
            assert!(s.stack_growth(u64::MAX).is_none());
            let mut larger = vec![0x42; capacity];
            assert!(!s.expand_stack(abi, full, &mut larger).unwrap().is_empty());
            assert!(s
                .read(full, before - STACK)
                .unwrap()
                .iter()
                .all(|b| *b == 0));
            assert_eq!(s.read(high, 10).unwrap(), b"kept-stack");
            assert_eq!(s.read(low, 9).unwrap(), b"kept-heap");
            let thread = s.at(THREAD + 2 * abi.width());
            assert_eq!(abi.pointer(&s, thread), Some(full));
            assert_eq!(s.access(STACK - 1), Access::None);
            assert_eq!(s.access(STACK), Access::Data);
            assert_eq!(s.access(0), Access::Code);
            assert!(!s.writable(s.at(0), 1));
            assert!(s.stack_growth(full).is_none());

            let cap = s.heap_capacity();
            assert!(s.growth(HEAP_SIZE + 1).is_none());
            assert!(s.extend(cap + 1, &mut []).is_err());
            assert_eq!(s.heap_capacity(), cap);
            let mut grown = vec![0x93; s.growth(cap + 1).unwrap()];
            s.extend(cap + 1, &mut grown).unwrap();
            assert_eq!(s.read(low, 9).unwrap(), b"kept-heap");
            assert_eq!(s.read(high, 10).unwrap(), b"kept-stack");
            assert!(s
                .read(s.at(HEAP + cap), cap)
                .unwrap()
                .iter()
                .all(|b| *b == 0));
            let (storage, pages) = s.mapping();
            let mut occupied = vec![false; storage.len() / PAGE];
            for (va, frame, _) in pages {
                let super::super::Backing::Private(physical) = frame else {
                    panic!("unexpected shared page")
                };
                assert!(va < SIZE);
                assert!(!occupied[physical / PAGE]);
                occupied[physical / PAGE] = true;
            }
        }
    }
}
