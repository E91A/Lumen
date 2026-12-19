use crate::{
    files::OpenFile,
    handoff, log,
    uefi::{BootServices, Handle},
};
use core::{mem::MaybeUninit, slice};
use lumen_boot_common::{
    memory, pe::PeInfo, Boot, BootKind, Firmware, Record, Region, Video, BOOT_BANKS, BOOT_MAGIC,
    FIXED_PAGES, MAX_BANKS, PAGE,
};

const MIB: usize = 1024 * 1024;
const ALLOCATE_MAX_ADDRESS: u32 = 1;
const LOADER_CODE: u32 = 1;
const LOADER_DATA: u32 = 2;
const ARENA_MIB: [usize; 32] = [
    112, 96, 80, 72, 64, 56, 48, 44, 40, 36, 32, 28, 26, 24, 22, 20, 19, 18, 16, 14, 12, 11, 10, 9,
    8, 7, 6, 5, 4, 3, 2, 1,
];

unsafe fn reserve(bs: &BootServices, kind: u32, bytes: usize) -> Option<usize> {
    let mut address = u32::MAX as usize;
    let pages = bytes / PAGE;
    if (bs.allocate_pages)(ALLOCATE_MAX_ADDRESS, kind, pages, &mut address) != 0 {
        return None;
    }
    if address == 0 || !address.is_multiple_of(PAGE) || address > (1usize << 32) - bytes {
        (bs.free_pages)(address, pages);
        return None;
    }
    Some(address)
}

pub unsafe fn boot(
    bs: &BootServices,
    image: Handle,
    video: Video,
    flags: u32,
    source: Option<(Record, OpenFile)>,
) {
    if let Some(kernel) =
        source.and_then(|(record, file)| Kernel::load(bs, record, file, video, flags))
    {
        handoff::enter(bs, image, kernel.boot, kernel.entry);
    }
}

struct Kernel<'a> {
    bs: &'a BootServices,
    boot: Boot,
    entry: usize,
}

impl Drop for Kernel<'_> {
    fn drop(&mut self) {
        unsafe {
            for bank in self.boot.banks[..BOOT_BANKS]
                .iter()
                .filter(|b| b.bytes != 0)
            {
                (self.bs.free_pages)(bank.base, bank.bytes / PAGE);
            }
            if self.boot.stack != 0 {
                (self.bs.free_pages)(self.boot.stack - PAGE, FIXED_PAGES);
            }
            (self.bs.free_pages)(self.boot.image, self.boot.image_bytes / PAGE);
        }
    }
}

impl<'a> Kernel<'a> {
    unsafe fn load(
        bs: &'a BootServices,
        record: Record,
        file: OpenFile,
        video: Video,
        flags: u32,
    ) -> Option<Self> {
        let mut prefix = [MaybeUninit::uninit(); PAGE];
        let header = file.read_exact(&mut prefix[..record.bytes.min(PAGE)])?;
        let image_bytes = PeInfo::image_size_from_header(header)?;
        let image = reserve(bs, LOADER_CODE, image_bytes)?;
        let mut kernel = Self {
            bs,
            entry: 0,
            boot: Boot {
                magic: BOOT_MAGIC,
                firmware: Firmware::Uefi,
                _pad0: [0; 3],
                flags,
                image,
                image_bytes,
                banks: [Region::default(); MAX_BANKS],
                source_bank: 0,
                stack: 0,
                video,
                memory_mib: 0,
                record,
                source_bytes: 0,
            },
        };
        kernel.boot.stack = reserve(bs, LOADER_DATA, FIXED_PAGES * PAGE)? + PAGE;
        kernel.reserve_banks();
        let Some(workspace) = memory::workspace(&kernel.boot.banks, &record, video) else {
            log!("BOOT insufficient physical workspace");
            return None;
        };
        kernel.boot.source_bank = workspace.source;
        kernel.boot.source_bytes = workspace.retained;
        let raw =
            slice::from_raw_parts_mut(workspace.address as *mut MaybeUninit<u8>, record.bytes);
        let bytes = file.finish_image(raw, header);
        drop(file);
        let Some(bytes) = bytes.filter(|data| record.matches(data)) else {
            log!("BOOT record or EFI checksum failure");
            return None;
        };
        let pe = PeInfo::parse(bytes)?;
        let dst = slice::from_raw_parts_mut(image as *mut MaybeUninit<u8>, image_bytes);
        kernel.entry = pe.load_into_uninit(bytes, dst, image)?.entry;
        if record.kind == BootKind::Setup && kernel.boot.source_bytes == 0 {
            log!("UEFI live-only boot, image verified and released");
        }
        log!("UEFI mode={:?} verified=true", record.kind);
        log!(
            "UEFI bytes={} video={}x{} stride={}",
            image_bytes,
            video.width,
            video.height,
            video.stride
        );
        Some(kernel)
    }

    unsafe fn reserve_banks(&mut self) {
        let extra = self.boot.image_bytes.saturating_sub(16 * MIB);
        let target = memory::initial_budget(self.boot.image_bytes);
        let mut total = 0;
        let mut ceiling = usize::MAX;
        for (index, bank) in self.boot.banks[..BOOT_BANKS].iter_mut().enumerate() {
            if index != 0 {
                ceiling = ceiling.min(target - total);
            }
            let bonus = if index == 0 { extra } else { 0 };
            for mib in ARENA_MIB {
                let bytes = mib * MIB + bonus;
                if bytes > ceiling {
                    continue;
                }
                if let Some(base) = reserve(self.bs, LOADER_DATA, bytes) {
                    *bank = Region { base, bytes };
                    total += bytes;
                    break;
                }
                ceiling = bytes - PAGE;
            }
            if bank.bytes == 0 || total >= target {
                break;
            }
        }
        log!(
            "UEFI page pool={}KiB banks={}",
            total / 1024,
            self.boot.banks.iter().filter(|b| b.bytes != 0).count()
        );
    }
}
