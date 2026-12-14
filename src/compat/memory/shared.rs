use super::{Access, Space, IMAGE_LIMIT, PAGE};

pub enum Backing {
    Private(usize),
    SharedCode(&'static [u8]),
}

impl Space<'_> {
    pub fn share_code(&mut self, image: &'static [u8]) -> usize {
        if !self.shared.is_empty()
            || !(image.as_ptr() as usize).is_multiple_of(PAGE)
            || self.bytes.len() < self.layout.required()
        {
            return 0;
        }
        let mut end = PAGE;
        let limit = image.len().min(IMAGE_LIMIT).min(self.bytes.len());
        while end + PAGE <= limit
            && self.access(end) == Access::Code
            && image[end..end + PAGE] == self.bytes[end..end + PAGE]
        {
            end += PAGE;
        }
        let size = end - PAGE;
        let Some(plan) = self.layout.share(size) else {
            return 0;
        };
        self.bytes.copy_within(end..self.layout.required(), PAGE);
        self.layout = plan;
        self.shared = &image[PAGE..end];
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

    #[test]
    fn only_identical_rx_pages_can_be_shared_and_remapping_keeps_the_rest_private() {
        let mut storage = vec![0; WORKING];
        let mut space = Space::new(&mut storage);
        space.reset(0x140000000);
        assert!(space.map(0, PAGE, Access::Read));
        assert!(space.map(PAGE, 3 * PAGE, Access::Code));
        assert!(space.map(4 * PAGE, PAGE, Access::Data));
        assert!(space.map(THREAD, PAGE, Access::Data));
        space.initialize(PAGE, &FILE.0[PAGE..]).unwrap();
        space.initialize(3 * PAGE + 2, b"relocation").unwrap();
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
        assert_eq!(space.share_code(&FILE.0[1..]), 0);
        assert_eq!(space.share_code(&FILE.0), 2 * PAGE);
        assert_eq!(space.share_code(&FILE.0), 0);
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
                Backing::SharedCode(data) => {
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
