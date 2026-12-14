use super::{Api, Arguments, Broker, Result, WinError, PROCESS_HEAP};
use crate::compat::memory::{Space, HEAP, HEAP_SIZE};

#[derive(Default, Copy, Clone)]
struct Block {
    start: usize,
    len: usize,
}

const BLOCKS: usize = 512;
pub(super) struct Heap {
    blocks: [Block; BLOCKS],
    count: usize,
}

impl Default for Heap {
    fn default() -> Self {
        Self {
            blocks: [Block::default(); BLOCKS],
            count: 0,
        }
    }
}

impl Broker {
    pub fn required_heap(&self, mem: &Space<'_>, api: Api, args: Arguments) -> Option<usize> {
        use Api::*;
        let [a, b, c, _] = args.registers;
        let size = match api {
            Malloc => a,
            Calloc => a.checked_mul(b)?,
            Realloc if b != 0 => {
                if a != 0 {
                    let (i, len) = self.heap.resize_plan(mem, a, b).ok()?;
                    if let Some(end) = self.heap.in_place(i, len) {
                        return Some(end - HEAP);
                    }
                }
                b
            }
            HeapAlloc if a == PROCESS_HEAP => c,
            GetCwd if a == 0 => (b as i32).max(4) as u64,
            _ => return None,
        };
        let (_, block) = self.heap.plan(size).ok()?;
        Some(block.start + block.len - HEAP)
    }
}

impl Heap {
    fn plan(&self, bytes: u64) -> Result<(usize, Block)> {
        if bytes > HEAP_SIZE as u64 || self.count == self.blocks.len() {
            return Err(WinError::NoMemory);
        }
        let len = (bytes.max(1) as usize).next_multiple_of(16);
        let mut start = HEAP;
        let mut idx = 0;
        while idx < self.count {
            let block = self.blocks[idx];
            if start + len <= block.start {
                break;
            }
            start = block.start + block.len;
            idx += 1;
        }
        if start + len > HEAP + HEAP_SIZE {
            return Err(WinError::NoMemory);
        }
        Ok((idx, Block { start, len }))
    }

    fn resize_plan(&self, mem: &Space<'_>, address: u64, size: u64) -> Result<(usize, usize)> {
        if size > HEAP_SIZE as u64 {
            return Err(WinError::NoMemory);
        }
        let index = self.blocks[..self.count]
            .iter()
            .position(|b| mem.at(b.start) == address)
            .ok_or(WinError::Parameter)?;
        Ok((index, (size as usize).next_multiple_of(16)))
    }

    fn in_place(&self, index: usize, len: usize) -> Option<usize> {
        let limit = self.blocks[..self.count]
            .get(index + 1)
            .map(|b| b.start)
            .unwrap_or(HEAP + HEAP_SIZE);
        let end = self.blocks[index].start + len;
        (end <= limit).then_some(end)
    }

    pub fn reallocate(&mut self, mem: &mut Space<'_>, address: u64, size: u64) -> Result<u64> {
        if address == 0 {
            return self.allocate(mem, size, false);
        }
        if size == 0 {
            self.free(mem, address)?;
            return Ok(0);
        }
        let (index, aligned) = self.resize_plan(mem, address, size)?;
        let current = self.blocks[index];
        if let Some(end) = self.in_place(index, aligned) {
            if end - HEAP > mem.heap_capacity() {
                return Err(WinError::NoMemory);
            }
            self.blocks[index].len = aligned;
            return Ok(address);
        }
        let next = self.allocate(mem, size, false)?;
        if mem.copy(next, address, current.len).is_none() {
            self.free(mem, next)?;
            return Err(WinError::BadPointer);
        }
        self.free(mem, address)?;
        Ok(next)
    }

    pub fn allocate(&mut self, mem: &mut Space<'_>, bytes: u64, zero: bool) -> Result<u64> {
        let (idx, Block { start, len }) = self.plan(bytes)?;
        if start + len - HEAP > mem.heap_capacity() {
            return Err(WinError::NoMemory);
        }
        let address = mem.at(start);
        if zero {
            mem.zero(address, len).ok_or(WinError::BadPointer)?;
        }
        self.blocks.copy_within(idx..self.count, idx + 1);
        self.blocks[idx] = Block { start, len };
        self.count += 1;
        Ok(address)
    }

    pub fn free(&mut self, mem: &Space<'_>, address: u64) -> Result<u64> {
        let idx = self.blocks[..self.count]
            .iter()
            .position(|b| mem.at(b.start) == address)
            .ok_or(WinError::Parameter)?;
        self.blocks.copy_within(idx + 1..self.count, idx);
        self.count -= 1;
        Ok(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::memory::{Access, SIZE};
    use std::vec;

    #[test]
    fn growth_preserves_previous_data_and_failure_does_not_free() {
        let mut bytes = vec![0; SIZE];
        let mut m = Space::new(&mut bytes);
        m.reset(0x400000);
        assert!(m.map(HEAP, HEAP_SIZE, Access::Data));
        let mut heap = Heap::default();
        let a = heap.allocate(&mut m, 8, false).unwrap();
        m.write(a, b"keep").unwrap();
        let b = heap.allocate(&mut m, 8, true).unwrap();
        let c = heap.reallocate(&mut m, a, 256).unwrap();
        assert_ne!(a, c);
        assert_eq!(m.read(c, 4).unwrap(), b"keep");
        assert_eq!(
            heap.reallocate(&mut m, c, u64::MAX),
            Err(WinError::NoMemory)
        );
        assert_eq!(heap.free(&m, b), Ok(1));
        assert_eq!(heap.reallocate(&mut m, c, 0), Ok(0));
        assert_eq!(heap.count, 0);
    }
}
