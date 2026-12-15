mod media;
use super::io;
use crate::log;
use core::{arch::asm, ptr::null_mut};
use lumen::devices::pixel::Format;
pub use lumen::pages::firmware::Region;
use lumen::pages::firmware::{self, Descriptor};
use lumen::storage::{BootKind, Record};
type Handle = usize;
type Status = usize;
const ERROR: usize = 1 << 63;
const UNSUPPORTED: Status = ERROR | 3;
pub const BOOT_BANKS: usize = 5;
const EXTRA_BANKS: usize = 8;
pub const MAX_BANKS: usize = BOOT_BANKS + EXTRA_BANKS;
const TARGET_BYTES: usize = 96 * 1024 * 1024;
const ARENA_MIB: [usize; 32] = [
    112, 96, 80, 72, 64, 56, 48, 44, 40, 36, 32, 28, 26, 24, 22, 20, 19, 18, 16, 14, 12, 11, 10, 9,
    8, 7, 6, 5, 4, 3, 2, 1,
];

pub const STACK_PAGES: usize = 512;
const PAGE: usize = 4096;
const MAP_PAGES: usize = 64;

pub const FIXED_PAGES: usize = 2 + STACK_PAGES;
const _: () = assert!(MAP_PAGES <= FIXED_PAGES && core::mem::size_of::<Boot>() <= PAGE);

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const GOP: Guid = Guid(
    0x9042a9de,
    0x23dc,
    0x4a38,
    [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a],
);
const IMAGE: Guid = Guid(
    0x5b1b31a1,
    0x9562,
    0x11d2,
    [0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);

#[repr(C)]
pub struct SystemTable {
    header: [u64; 3],
    firmware_vendor: usize,
    firmware_revision: u32,
    console: [usize; 6],
    runtime_services: usize,
    boot: *const BootServices,
}

#[repr(C)]
struct BootServices {
    header: [u64; 3],
    priority: [usize; 2],
    allocate_pages: unsafe extern "efiapi" fn(u32, u32, usize, *mut usize) -> Status,
    free_pages: usize,
    get_memory_map:
        unsafe extern "efiapi" fn(*mut usize, usize, *mut usize, *mut usize, *mut u32) -> Status,
    allocate_pool: usize,
    free_pool: unsafe extern "efiapi" fn(*mut Info) -> Status,
    events_and_protocols: [usize; 9],
    handle_protocol:
        unsafe extern "efiapi" fn(Handle, &Guid, *mut *mut core::ffi::c_void) -> Status,
    configuration_and_images: [usize; 9],
    exit_boot_services: unsafe extern "efiapi" fn(usize, usize) -> Status,
    timers_and_handles: [usize; 10],
    locate_protocol: unsafe extern "efiapi" fn(&Guid, usize, *mut *mut Graphics) -> Status,
}

const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(SystemTable, boot) == 96);
    assert!(offset_of!(BootServices, allocate_pages) == 40);
    assert!(offset_of!(BootServices, get_memory_map) == 56);
    assert!(offset_of!(BootServices, free_pool) == 72);
    assert!(offset_of!(BootServices, handle_protocol) == 152);
    assert!(offset_of!(BootServices, exit_boot_services) == 232);
    assert!(offset_of!(BootServices, locate_protocol) == 320);
};

#[repr(C)]
struct LoadedImage {
    revision: u32,
    parent: usize,
    system: usize,
    device: usize,
    path: usize,
    reserved: usize,
    options_len: u32,
    options: usize,
    base: usize,
    size: usize,
}

#[repr(C)]
struct Graphics {
    query: unsafe extern "efiapi" fn(*mut Graphics, u32, *mut usize, *mut *mut Info) -> Status,
    set: unsafe extern "efiapi" fn(*mut Graphics, u32) -> Status,
    blit: usize,
    mode: *const Mode,
}
#[repr(C)]
struct Mode {
    count: u32,
    number: u32,
    info: *const Info,
    info_len: usize,
    framebuffer: usize,
    capacity: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Info {
    version: u32,
    width: u32,
    height: u32,
    format: u32,
    masks: [u32; 4],
    stride: u32,
}

#[derive(Clone, Copy)]
pub struct Video {
    pub address: usize,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub format: Format,
}

#[derive(Clone, Copy)]
pub struct Boot {
    pub image: usize,
    pub image_bytes: usize,
    pub banks: [Region; MAX_BANKS],
    pub source_bank: usize,
    pub stack: usize,
    pub video: Video,
    pub memory_mib: usize,
    pub record: Record,
    pub source_bytes: usize,
}

unsafe fn graphics(bs: &BootServices) -> Option<Video> {
    let mut g: *mut Graphics = null_mut();
    if (bs.locate_protocol)(&GOP, 0, &mut g) != 0 || g.is_null() || (*g).mode.is_null() {
        return None;
    }
    let candidates = [
        (1280, 800),
        (1280, 720),
        (1366, 768),
        (1600, 900),
        (1920, 1080),
        (1024, 768),
        (1360, 768),
        (1440, 900),
        (1280, 1024),
        (1680, 1050),
    ];
    let mut best = candidates.len();
    let mut mode = 0;
    for n in 0..(*(*g).mode).count.min(1024) {
        let mut p: *mut Info = null_mut();
        let mut len = 0;
        if ((*g).query)(g, n, &mut len, &mut p) == 0 && !p.is_null() {
            if len < core::mem::size_of::<Info>() {
                (bs.free_pool)(p);
                continue;
            }
            let current = *p;
            (bs.free_pool)(p);
            if Format::from_gop(current.format, current.masks).is_some() {
                if let Some(rank) = candidates
                    .iter()
                    .position(|&s| s == (current.width, current.height))
                {
                    if rank < best {
                        best = rank;
                        mode = n;
                    }
                }
            }
        }
    }
    if best == candidates.len() || ((*g).set)(g, mode) != 0 {
        return None;
    }
    let m = (*g).mode.as_ref()?;
    if m.info_len < core::mem::size_of::<Info>() {
        return None;
    }
    let v = *m.info.as_ref()?;
    let format = Format::from_gop(v.format, v.masks)?;
    let size = (v.stride as usize)
        .checked_mul(v.height as usize)?
        .checked_mul(format.bytes())?;
    if size > m.capacity
        || m.framebuffer.checked_add(size)? > 1 << 40
        || v.stride < v.width
        || v.stride > 8192
        || m.framebuffer == 0
        || !m.framebuffer.is_multiple_of(4)
        || !candidates.contains(&(v.width, v.height))
    {
        return None;
    }
    Some(Video {
        address: m.framebuffer,
        width: v.width as usize,
        height: v.height as usize,
        stride: v.stride as usize,
        format,
    })
}

unsafe fn reserve(bs: &BootServices, pages: usize) -> Option<usize> {
    let mut address = 0xffff_ffff;

    if (bs.allocate_pages)(1, 2, pages, &mut address) != 0 {
        return None;
    }
    Some(address)
}

unsafe fn prepare(image: Handle, system: *const SystemTable) -> Option<(Boot, usize)> {
    let bs = system.as_ref()?.boot.as_ref()?;
    let mut raw = core::ptr::null_mut();
    if (bs.handle_protocol)(image, &IMAGE, &mut raw) != 0 || raw.is_null() {
        return None;
    }
    let loaded = raw.cast::<LoadedImage>();
    let video = graphics(bs)?;
    let map = reserve(bs, FIXED_PAGES)?;
    let stack = map + PAGE;

    let loaded_bytes = (*loaded).size.min(48 * 1024 * 1024);
    let extra = loaded_bytes.saturating_sub(16 * 1024 * 1024).div_ceil(PAGE);

    let mut banks = [Region::default(); MAX_BANKS];
    let mut total = 0usize;

    let target = 76 * 1024 * 1024 + extra * PAGE;
    for (i, bank) in banks[..BOOT_BANKS].iter_mut().enumerate() {
        let more = if i == 0 { extra } else { 0 };
        let Some(region) = ARENA_MIB.into_iter().find_map(|mib| {
            let pages = mib * 1024 * 1024 / PAGE + more;
            if i != 0 && pages * PAGE > target - total {
                return None;
            }
            reserve(bs, pages).map(|base| Region {
                base,
                bytes: pages * PAGE,
            })
        }) else {
            break;
        };
        total += region.bytes;
        *bank = region;
        if total >= target {
            break;
        }
    }
    log!(
        "UEFI page pool={}KiB banks={}",
        total / 1024,
        banks.iter().filter(|b| b.bytes != 0).count()
    );
    let (record, source_bank, source_bytes) = match media::read(bs, (*loaded).device, &banks) {
        Some(result) => result,
        None => {
            log!("BOOT record or EFI checksum failure");
            return None;
        }
    };
    if record.bytes > loaded_bytes.max(16 * 1024 * 1024) {
        return None;
    }
    if record.kind == BootKind::Setup && source_bytes == 0 {
        log!("UEFI live-only boot, image verified and released");
    }
    let pixel_bytes = if total >= 36 * 1024 * 1024 { 8 } else { 4 };
    let frame = (video.width * video.height * 4).next_multiple_of(PAGE);
    let largest = banks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            b.bytes
                - if i == source_bank {
                    source_bytes.next_multiple_of(PAGE)
                } else {
                    0
                }
        })
        .max()?;
    if total
        < source_bytes.next_multiple_of(PAGE)
            + video.width * video.height * pixel_bytes
            + 8 * 1024 * 1024
        || largest < frame + 1024 * 1024
    {
        log!(
            "BOOT insufficient physical workspace largest={}KiB frame={}KiB pinned={}KiB",
            largest / 1024,
            frame / 1024,
            source_bytes / 1024
        );
        return None;
    }
    log!("UEFI mode={:?} verified=true", record.kind);
    let boot = Boot {
        record,
        source_bytes,
        image: (*loaded).base,
        image_bytes: (*loaded).size,
        banks,
        source_bank,
        stack,
        video,
        memory_mib: 0,
    };
    if boot.image.checked_add(boot.image_bytes)? > 1 << 32 {
        return None;
    }
    log!(
        "UEFI bytes={} video={}x{} stride={}",
        boot.image_bytes,
        video.width,
        video.height,
        video.stride
    );
    Some((boot, map))
}

unsafe fn collect_memory(boot: &mut Boot, map: usize, length: usize, step: usize) {
    let count = length / step;
    let descriptors = (0..count).map(|i| {
        let entry = (map + i * step) as *const u64;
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
    let budget = TARGET_BYTES.saturating_sub(reserved);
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
        base: map,
        bytes: FIXED_PAGES * PAGE,
    };
    let video = boot.video;
    let scanout = (video.stride * video.height).max(1920 * 1080) * video.format.bytes();
    protected[BOOT_BANKS + 2] = Region {
        base: video.address,
        bytes: scanout,
    };
    if let Some(extra) = firmware::reusable::<EXTRA_BANKS>(descriptors, &protected, budget) {
        boot.banks[BOOT_BANKS..].copy_from_slice(&extra);
    }
}

#[no_mangle]
pub unsafe extern "efiapi" fn efi_main(image: Handle, system: *const SystemTable) -> Status {
    if io::in_qemu() {
        io::serial_init();
    }
    let extended = core::arch::x86_64::__cpuid(0x80000000).eax;
    if extended < 0x80000001 || core::arch::x86_64::__cpuid(0x80000001).edx & (1 << 20) == 0 {
        return UNSUPPORTED;
    }
    log!("LUMEN boot x86_64");
    let Some((mut boot, map)) = prepare(image, system) else {
        log!("BOOT failed: check RAM and UEFI graphics modes");
        return UNSUPPORTED;
    };
    let bs = &*(*system).boot;
    for _ in 0..4 {
        let (mut length, mut key, mut step, mut version) = (MAP_PAGES * PAGE, 0, 0, 0);
        if (bs.get_memory_map)(&mut length, map, &mut key, &mut step, &mut version) != 0
            || step < 40
            || !step.is_multiple_of(8)
            || length > MAP_PAGES * PAGE
            || !length.is_multiple_of(step)
        {
            break;
        }
        if (bs.exit_boot_services)(image, key) == 0 {
            asm!("cli", options(nostack, nomem));

            if version == 1 {
                collect_memory(&mut boot, map, length, step);
            }
            let param = map as *mut Boot;
            param.write(boot);
            asm!(
                "mov rsp, {top}", "sub rsp, 32", "call {entry}", "ud2",
                top=in(reg) boot.stack + (STACK_PAGES+1)*PAGE,
                in("rcx") param, entry=sym crate::kernel,
                options(noreturn)
            );
        }
    }
    io::stop()
}
