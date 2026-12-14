pub struct PageWindow<'a, const N: usize, const BLOCK: usize> {
    blocks: [Option<&'a mut [u8]>; N],
    count: usize,
}

impl<'a, const N: usize, const BLOCK: usize> Default for PageWindow<'a, N, BLOCK> {
    fn default() -> Self {
        assert!(BLOCK > 0 && N > 0 && N <= usize::MAX / BLOCK);
        Self {
            blocks: [const { None }; N],
            count: 0,
        }
    }
}

impl<'a, const N: usize, const BLOCK: usize> PageWindow<'a, N, BLOCK> {
    pub fn committed(&self) -> usize {
        self.count * BLOCK
    }

    pub fn append(&mut self, data: &'a mut [u8]) -> Result<(), &'a mut [u8]> {
        if data.len() != BLOCK || self.count == N {
            return Err(data);
        }
        self.blocks[self.count] = Some(data);
        self.count += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> Option<&'a mut [u8]> {
        self.count = self.count.checked_sub(1)?;
        self.blocks[self.count].take()
    }

    pub fn blocks(&mut self) -> impl Iterator<Item = (usize, &mut [u8])> + use<'_, 'a, N, BLOCK> {
        self.blocks[..self.count]
            .iter_mut()
            .enumerate()
            .filter_map(|(i, b)| b.as_deref_mut().map(|bytes| (i * BLOCK, bytes)))
    }

    pub fn contains(&self, at: usize, length: usize) -> bool {
        length != 0
            && at
                .checked_add(length)
                .is_some_and(|end| end <= self.committed())
    }

    pub fn contiguous(&self, at: usize, length: usize) -> Option<&[u8]> {
        if !self.contains(at, length) {
            return None;
        }
        let start = at % BLOCK;
        self.blocks[at / BLOCK]
            .as_deref()?
            .get(start..start.checked_add(length)?)
    }

    pub fn read(&self, mut at: usize, mut target: &mut [u8]) -> Option<()> {
        if !self.contains(at, target.len()) {
            return None;
        }
        while !target.is_empty() {
            let from = at % BLOCK;
            let source = &self.blocks[at / BLOCK].as_deref()?[from..];
            let (part, remaining) = target.split_at_mut(source.len().min(target.len()));
            part.copy_from_slice(&source[..part.len()]);
            target = remaining;
            at += part.len();
        }
        Some(())
    }

    pub fn write(&mut self, mut at: usize, mut source: &[u8]) -> Option<()> {
        if !self.contains(at, source.len()) {
            return None;
        }
        while !source.is_empty() {
            let from = at % BLOCK;
            let target = &mut self.blocks[at / BLOCK].as_deref_mut()?[from..];
            let count = source.len().min(target.len());
            target[..count].copy_from_slice(&source[..count]);
            source = &source[count..];
            at += count;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_windows_span_disjoint_blocks_and_stop_at_either_edge() {
        let mut a = [0; 8];
        let mut b = [0; 8];
        let mut c = [0; 8];
        let mut pages = PageWindow::<3, 8>::default();
        for block in [&mut c, &mut a, &mut b] {
            pages.append(block).unwrap();
        }
        assert_eq!(pages.committed(), 24);
        assert!(pages.write(6, b"hello, world!").is_some());
        assert_eq!(pages.contiguous(8, 8), Some(&b"llo, wor"[..]));
        assert!(pages.contiguous(6, 13).is_none());
        let mut data = [0; 13];
        pages.read(6, &mut data).unwrap();
        assert_eq!(&data, b"hello, world!");
        assert!(pages.write(usize::MAX, b"x").is_none());
        assert!(pages.write(17, b"cannot fit").is_none());
        assert!(pages.read(usize::MAX - 2, &mut data).is_none());
        assert_eq!(pages.pop().unwrap(), b"ld!\0\0\0\0\0");
        assert!(pages.read(6, &mut data).is_none());
        assert_eq!(&data, b"hello, world!");
        assert_eq!(pages.committed(), 16);
    }

    #[test]
    fn invalid_blocks_never_change_the_mapping() {
        let mut bytes = [[3; 4], [9; 4]];
        let [first, second] = &mut bytes;
        let mut wrong = [1; 2];
        let mut pages = PageWindow::<1, 4>::default();
        assert!(pages.pop().is_none());
        assert!(pages.append(&mut wrong).is_err());
        assert!(pages.append(first).is_ok());
        assert_eq!(pages.append(second).unwrap_err(), [9; 4]);
        assert_eq!(pages.blocks().count(), 1);
        assert_eq!(pages.contiguous(0, 4).unwrap(), [3; 4]);
        assert!(!pages.contains(4, 1));
        assert!(!pages.contains(0, 0));
    }
}
