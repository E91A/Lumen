use std::{cmp::Reverse, collections::BinaryHeap};

const BITS: u8 = 11;
const SYMBOLS: usize = 256;
const ENTRIES: usize = 1 << BITS;

#[derive(Default, Clone, Copy)]
struct Code {
    value: u32,
    len: u8,
}

pub struct Book([Code; SYMBOLS]);

impl Book {
    pub fn new(frequency: &[usize; SYMBOLS]) -> Self {
        Self::limited(frequency, SYMBOLS)
    }

    pub fn limited(frequency: &[usize; SYMBOLS], used: usize) -> Self {
        assert!((2..=SYMBOLS).contains(&used));
        let mut minimum = 1;
        loop {
            let mut queue = BinaryHeap::new();
            for (i, n) in frequency[..used].iter().enumerate() {
                queue.push(Reverse(((*n).max(minimum), i)));
            }
            let mut tree = [(0, 0); SYMBOLS - 1];
            for (i, pair) in tree[..used - 1].iter_mut().enumerate() {
                let Reverse((a, left)) = queue.pop().unwrap();
                let Reverse((b, right)) = queue.pop().unwrap();
                *pair = (left, right);
                queue.push(Reverse((a + b, SYMBOLS + i)));
            }
            let mut book = Self([Code::default(); SYMBOLS]);
            if book.assign(&tree, SYMBOLS + used - 2, 0, 0) {
                return book;
            }

            minimum *= 2;
        }
    }

    fn assign(&mut self, tree: &[(usize, usize)], i: usize, value: u32, len: u8) -> bool {
        if len > BITS {
            return false;
        }
        if i < SYMBOLS {
            self.0[i] = Code { value, len };
            return true;
        }
        let (left, right) = tree[i - SYMBOLS];
        self.assign(tree, left, value, len + 1)
            && self.assign(tree, right, value | (1 << len), len + 1)
    }

    pub fn append_lookup(&self, out: &mut Vec<u8>) {
        let mut lookup = [0u16; ENTRIES];
        for (symbol, code) in self.0.iter().enumerate() {
            if code.len == 0 {
                continue;
            }
            for i in (code.value as usize..ENTRIES).step_by(1 << code.len) {
                assert_eq!(lookup[i], 0);
                lookup[i] = (u16::from(code.len) << 8) | symbol as u16;
            }
        }
        for word in lookup {
            assert_ne!(word, 0);
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
}

#[derive(Default)]
pub struct Stream {
    bytes: Vec<u8>,
    bits: u32,
    buffered: u8,
}

impl Stream {
    pub fn position(&self) -> u32 {
        self.bytes.len() as u32 * 8 + u32::from(self.buffered)
    }

    pub fn symbol(&mut self, book: &Book, token: usize) {
        let code = book.0[token];
        assert_ne!(code.len, 0);
        self.write(code.value, code.len);
    }

    pub fn write(&mut self, value: u32, len: u8) {
        debug_assert!(len <= 24 && value < (1 << len));
        self.bits |= value << self.buffered;
        self.buffered += len;
        while self.buffered >= 8 {
            self.bytes.push(self.bits as u8);
            self.bits >>= 8;
            self.buffered -= 8;
        }
    }

    pub fn align(&mut self) {
        if self.buffered != 0 {
            self.write(0, 8 - self.buffered);
        }
    }

    pub fn finish(self, out: &mut Vec<u8>) {
        out.extend(self.bytes);

        out.extend_from_slice(&(self.bits as u64).to_le_bytes());
    }
}
