use crate::uefi::{BootServices, Handle, INVALID_PARAMETER};
use core::arch::asm;
use lumen_boot_common::{
    memory::{self, Descriptor},
    Boot, Region, BOOT_BANKS, EXTRA_BANKS, FIXED_PAGES, PAGE, STACK_PAGES,
};

const MAP_BYTES: usize = 64 * PAGE;
const _: () = assert!(MAP_BYTES <= FIXED_PAGES * PAGE);

struct MemoryMap {
    base: usize,
    length: usize,
    step: usize,
    key: usize,
    version: u32,
}

impl MemoryMap {
    unsafe fn read(bs: &BootServices, base: usize) -> Option<Self> {
        let mut map = Self {
            base,
            length: MAP_BYTES,
            step: 0,
            key: 0,
            version: 0,
        };
        if (bs.get_memory_map)(
            &mut map.length,
            base,
            &mut map.key,
            &mut map.step,
            &mut map.version,
        ) != 0
            || map.step < 40
            || !map.step.is_multiple_of(8)
            || map.length > MAP_BYTES
            || map.length == 0
            || !map.length.is_multiple_of(map.step)
        {
            return None;
        }
        Some(map)
    }

    unsafe fn collect(&self, boot: &mut Boot) {
        let descriptors = (0..self.length).step_by(self.step).map(|offset| {
            let entry = (self.base + offset) as *const u64;
            Descriptor {
                kind: entry.cast::<u32>().read(),
                base: entry.add(1).read() as usize,
                pages: entry.add(3).read() as usize,
                attributes: entry.add(4).read(),
            }
        });
        let total = descriptors
            .clone()
            .filter(|d| matches!(d.kind, 1..=7 | 9 | 10))
            .fold(0usize, |n, d| n.saturating_add(d.pages));
        boot.memory_mib = total.saturating_add(128) / 256;

        let reserved = boot.banks.iter().map(|r| r.bytes).sum::<usize>();
        let budget = memory::TARGET_BYTES.saturating_sub(reserved);
        if budget == 0 {
            return;
        }
        let mut protected = [Region::default(); BOOT_BANKS + 3];
        protected[..BOOT_BANKS].copy_from_slice(&boot.banks[..BOOT_BANKS]);
        protected[BOOT_BANKS] = Region {
            base: boot.image,
            bytes: boot.image_bytes.next_multiple_of(PAGE),
        };
        protected[BOOT_BANKS + 1] = Region {
            base: self.base,
            bytes: FIXED_PAGES * PAGE,
        };
        let video = boot.video;
        let scanout = (video.stride * video.height).max(1920 * 1080) * video.format.bytes();
        protected[BOOT_BANKS + 2] = Region {
            base: video.address,
            bytes: scanout,
        };
        if let Some(extra) = memory::reusable::<EXTRA_BANKS>(descriptors, &protected, budget) {
            boot.banks[BOOT_BANKS..].copy_from_slice(&extra);
        }
    }
}

pub unsafe fn enter(bs: &BootServices, image: Handle, mut boot: Boot, entry: usize) {
    let base = boot.stack - PAGE;
    let Some(mut map) = MemoryMap::read(bs, base) else {
        return;
    };
    for _ in 0..4 {
        match (bs.exit_boot_services)(image, map.key) {
            0 => {
                asm!("cli", "cld", options(nostack));
                if map.version == 1 {
                    map.collect(&mut boot);
                }
                let param = base as *mut Boot;
                param.write(boot);
                asm!(
                    "mov rsp, {top}",
                    "sub rsp, 32",
                    "call {entry}",
                    "ud2",
                    top = in(reg) boot.stack + (STACK_PAGES + 1) * PAGE,
                    in("rcx") param,
                    entry = in(reg) entry,
                    options(noreturn)
                );
            }
            INVALID_PARAMETER => {
                let Some(next) = MemoryMap::read(bs, base) else {
                    break;
                };
                map = next;
            }
            _ => break,
        }
    }
    panic!("UEFI exit failed")
}
