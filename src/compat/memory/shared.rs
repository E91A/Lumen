use super::{Access, Layout, Space, IMAGE_LIMIT, PAGE};

const WORDS: usize = (IMAGE_LIMIT / PAGE).div_ceil(64);

pub enum Backing {
    Private(usize),
    SharedImage(&'static [u8]),
}

#[derive(Default)]
pub(super) struct SharedImage {
    bytes: &'static [u8],
    masks: [u64; WORDS],
    prefix: [u16; WORDS],
}

impl SharedImage {
    fn find(space: &Space<'_>, image: &'static [u8]) -> Self {
        let Layout::Packed { image: size, .. } = space.layout else {
            return Self::default();
        };
        let limit = image.len().min(size) / PAGE * PAGE;
        let mut result = Self::default();
        for at in (PAGE..limit).step_by(PAGE) {
            if !matches!(space.access(at), Access::Code | Access::Read)
                || image[at..at + PAGE] != space.bytes[at..at + PAGE]
            {
                continue;
            }
            let index = at / PAGE;
            result.masks[index / 64] |= 1 << (index % 64);
        }
        let mut count = 0;
        for (prefix, mask) in result.prefix.iter_mut().zip(result.masks) {
            *prefix = count;
            count += mask.count_ones() as u16;
        }
        if count > 0 {
            result.bytes = &image[..limit];
        }
        result
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    fn includes(&self, at: usize) -> bool {
        if at >= self.bytes.len() {
            return false;
        }
        let page = at / PAGE;
        self.masks[page / 64] & (1 << (page % 64)) != 0
    }

    fn count_before(&self, page: usize) -> usize {
        let word = page / 64;
        if word == WORDS {
            return self.prefix[WORDS - 1] as usize + self.masks[WORDS - 1].count_ones() as usize;
        }
        let low = (1u64 << (page % 64)) - 1;
        self.prefix[word] as usize + (self.masks[word] & low).count_ones() as usize
    }

    pub fn private_offset(&self, at: usize) -> Option<usize> {
        if self.includes(at) {
            return None;
        }
        at.checked_sub(self.count_before(at / PAGE) * PAGE)
    }

    pub fn page(&self, at: usize) -> Option<&'static [u8]> {
        (at.is_multiple_of(PAGE) && self.includes(at)).then(|| &self.bytes[at..at + PAGE])
    }

    pub fn read(&self, at: usize, len: usize) -> Option<&'static [u8]> {
        let end = at.checked_add(len)?;
        let data = self.bytes.get(at..end)?;
        let start = at / PAGE;
        let limit = end.div_ceil(PAGE);
        (self.count_before(limit) - self.count_before(start) == limit - start).then_some(data)
    }

    fn pack(&self, storage: &mut [u8]) {
        let mut start = PAGE;
        let mut packed = PAGE;
        for at in (PAGE..self.bytes.len()).step_by(PAGE) {
            if !self.includes(at) {
                continue;
            }
            if at > start {
                storage.copy_within(start..at, packed);
                packed += at - start;
            }
            start = at + PAGE;
        }
        storage.copy_within(start.., packed);
    }
}

impl Space<'_> {
    pub fn share_image(&mut self, image: &'static [u8]) -> usize {
        if !self.shared.is_empty()
            || !(image.as_ptr() as usize).is_multiple_of(PAGE)
            || self.bytes.len() < self.layout.required()
        {
            return 0;
        }
        let shared = SharedImage::find(self, image);
        let size = shared.count_before(IMAGE_LIMIT / PAGE) * PAGE;
        let Some(plan) = self.layout.share(size) else {
            return 0;
        };
        shared.pack(&mut self.bytes[..self.layout.required()]);
        self.layout = plan;
        self.shared = shared;
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::{
        abi::Abi,
        memory::{HEAP, SIZE, THREAD, WORKING},
    };
    use std::vec;

    #[repr(C, align(4096))]
    struct Sample([u8; PAGE * 5]);
    static FILE: Sample = Sample([0x83; PAGE * 5]);

    #[repr(C, align(4096))]
    struct LargeImage([u8; IMAGE_LIMIT]);

    static IMAGE: LargeImage = LargeImage([0x54; IMAGE_LIMIT]);

    #[test]
    fn read_only_sharing_skips_relocations_and_writable_data_across_word_boundaries() {
        let mut storage = vec![0; WORKING];
        let mut space = Space::new(&mut storage);
        space.reset(0x140000000);
        let mut expected = vec![false; IMAGE_LIMIT / PAGE];
        for (page, shared) in expected.iter_mut().enumerate() {
            let at = page * PAGE;
            let access = match page {
                0 => Access::Read,
                1..=62 => Access::Code,
                63..=65 => Access::Read,
                66 => Access::Data,
                n if n % 17 == 0 => Access::Data,
                _ => Access::Read,
            };
            assert!(space.map(at, PAGE, access));
            space.initialize(at, &IMAGE.0[at..at + PAGE]).unwrap();
            let modified = page % 9 == 0 && page != 63;
            if modified {
                space.initialize(at + PAGE - 1, &[0x92]).unwrap();
            }
            *shared = page != 0 && !modified && access != Access::Data;
        }
        space.pack(IMAGE_LIMIT).unwrap();
        let initial = space.layout.required();
        let saving = expected.iter().filter(|&&v| v).count() * PAGE;
        assert_eq!(space.share_image(&IMAGE.0), saving);
        assert_eq!(space.layout.required(), initial - saving);
        space.trim();
        assert_eq!(space.backing_bytes(), initial - saving);
        assert_eq!(
            space
                .read(space.at(63 * PAGE + 3), 3 * PAGE - 3)
                .unwrap()
                .as_ptr(),
            IMAGE.0[63 * PAGE + 3..].as_ptr()
        );
        assert!(space.read(space.at(63 * PAGE), 4 * PAGE).is_none());
        assert!(space.read(space.at(66 * PAGE - 2), 4).is_none());
        assert!(space.read(space.at(66 * PAGE), usize::MAX).is_none());
        assert_eq!(space.read(space.at(IMAGE_LIMIT - 1), 1), Some(&[0x54][..]));
        assert!(space.write(space.at(64 * PAGE), b"forbidden").is_none());
        assert!(space.write(space.at(66 * PAGE), b"private").is_some());
        assert_eq!(
            space.read(space.at(66 * PAGE), 7),
            Some(b"private".as_slice())
        );
        let mut mixed = vec![0; PAGE + 9];
        space
            .read_into(space.at(66 * PAGE - 6), &mut mixed)
            .unwrap();
        assert_eq!(&mixed[..13], b"TTTTTTprivate");
        assert!(mixed[13..].iter().all(|&b| b == 0x54));
        let mut rejected = [3u8; 16];
        assert!(space
            .read_into(space.at(IMAGE_LIMIT - 9), &mut rejected)
            .is_none());
        assert_eq!(rejected, [3; 16]);
        assert!(space.read_into(u64::MAX, &mut rejected).is_none());
        assert_eq!(rejected, [3; 16]);
        assert_eq!(space.read(space.at(72 * PAGE - 1), 1), Some(&[0x54][..]));
        assert_eq!(space.read(space.at(73 * PAGE - 1), 1), Some(&[0x92][..]));
        let (bytes, mapping) = space.mapping();
        let mut private = 0;
        for (at, backing, access) in mapping {
            match backing {
                Backing::Private(index) => {
                    assert!(!expected[at / PAGE]);
                    assert_eq!(index, private);
                    assert!(index + PAGE <= bytes.len());
                    private += PAGE;
                }
                Backing::SharedImage(frame) => {
                    assert!(expected[at / PAGE]);
                    assert!(matches!(access, Access::Read | Access::Code));
                    assert_eq!(frame.as_ptr(), IMAGE.0[at..].as_ptr());
                    assert_eq!(frame.len(), PAGE);
                }
            }
        }
        assert_eq!(private + saving, IMAGE_LIMIT);
    }

    #[test]
    fn relocated_and_writable_pages_remain_private_after_sharing_code() {
        let mut storage = vec![0; WORKING];
        let mut space = Space::new(&mut storage);
        space.reset(0x140000000);
        assert!(space.map(0, PAGE, Access::Read));
        assert!(space.map(PAGE, 3 * PAGE, Access::Code));
        assert!(space.map(4 * PAGE, PAGE, Access::Data));
        assert!(space.map(THREAD, PAGE, Access::Data));
        space.initialize(PAGE, &FILE.0[PAGE..]).unwrap();
        space.initialize(3 * PAGE + 2, b"relocation").unwrap();
        assert_eq!(space.share_image(&FILE.0), 0);
        space.pack(5 * PAGE).unwrap();
        assert!(space.map(
            space.stack_start(),
            SIZE - space.stack_start(),
            Access::Data
        ));
        space.extend(524288, &mut []).unwrap();
        space.write(space.at(HEAP + 12), b"heap").unwrap();
        space.write(space.at(SIZE - 6), b"canary").unwrap();
        let initial = space.layout.required();
        assert_eq!(space.share_image(&FILE.0[1..]), 0);
        assert_eq!(space.share_image(&FILE.0), 2 * PAGE);
        assert_eq!(space.share_image(&FILE.0), 0);
        assert_eq!(space.layout.required(), initial - 2 * PAGE);
        assert_eq!(
            space.read(space.at(PAGE), 2 * PAGE).unwrap().as_ptr(),
            FILE.0[PAGE..].as_ptr()
        );
        assert_eq!(
            space.read(space.at(3 * PAGE + 2), 10).unwrap(),
            b"relocation"
        );
        assert!(space.write(space.at(PAGE + 10), b"edit").is_none());
        assert!(space.write(space.at(4 * PAGE + 10), b"edit").is_some());
        space
            .expand_stack(Abi::X64, space.at(space.stack_start() - 1), &mut [])
            .unwrap();
        space.extend(751000, &mut []).unwrap();
        space.trim();
        assert_eq!(space.read(space.at(HEAP + 12), 4).unwrap(), b"heap");
        assert_eq!(space.read(space.at(SIZE - 6), 6).unwrap(), b"canary");
        assert_eq!(space.read(space.at(4 * PAGE + 10), 4).unwrap(), b"edit");
        let (bytes, pages) = space.mapping();
        let mut count = 0;
        for (off, backing, access) in pages {
            match backing {
                Backing::Private(n) => assert!(n + PAGE <= bytes.len()),
                Backing::SharedImage(data) => {
                    assert_eq!(access, Access::Code);
                    assert_eq!(data.as_ptr(), FILE.0[off..].as_ptr());
                    count += 1;
                }
            }
        }
        assert_eq!(count, 2);
        space.release();
        assert!(space.read(space.at(PAGE), 1).is_none());
    }
}
