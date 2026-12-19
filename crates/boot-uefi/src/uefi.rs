use core::{
    arch::asm,
    ffi::c_void,
    fmt::{self, Write},
    mem::MaybeUninit,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
};
use lumen_boot_common::{PixelFormat, Video, CANDIDATE_MODES};

pub type Handle = usize;
pub type Status = usize;

pub const ERROR: usize = 1 << 63;
pub const UNSUPPORTED: Status = ERROR | 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

pub const GOP_GUID: Guid = Guid(
    0x9042a9de,
    0x23dc,
    0x4a38,
    [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a],
);
pub const LOADED_IMAGE_GUID: Guid = Guid(
    0x5b1b31a1,
    0x9562,
    0x11d2,
    [0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);
pub const SIMPLE_FS_GUID: Guid = Guid(
    0x964e5b22,
    0x6459,
    0x11d2,
    [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);
pub const DEVICE_PATH_GUID: Guid = Guid(
    0x09576e91,
    0x6d3f,
    0x11d2,
    [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);

#[repr(C)]
pub struct InputKey {
    pub scan_code: u16,
    pub unicode_char: u16,
}

#[repr(C)]
pub struct SimpleTextInput {
    pub reset: unsafe extern "efiapi" fn(*mut Self, u8) -> Status,
    pub read_key_stroke: unsafe extern "efiapi" fn(*mut Self, *mut InputKey) -> Status,
}

#[repr(C)]
pub struct SimpleTextOutput {
    pub reset: unsafe extern "efiapi" fn(*mut Self, u8) -> Status,
    pub output_string: unsafe extern "efiapi" fn(*mut Self, *const u16) -> Status,
    pub test_string: usize,
    pub query_mode: usize,
    pub set_mode: usize,
    pub set_attribute: usize,
    pub clear_screen: unsafe extern "efiapi" fn(*mut Self) -> Status,
    pub set_cursor_position: unsafe extern "efiapi" fn(*mut Self, usize, usize) -> Status,
}

#[repr(C)]
pub struct RuntimeServices {
    pub header: [u64; 3],
    pub time: [usize; 4],
    pub virtual_mem: [usize; 2],
    pub variables: [usize; 3],
    pub monotonic: usize,
    pub reset_system: unsafe extern "efiapi" fn(u32, Status, usize, *const c_void) -> !,
}

#[repr(C)]
pub struct SystemTable {
    pub header: [u64; 3],
    pub firmware_vendor: usize,
    pub firmware_revision: u32,
    pub con_in_handle: Handle,
    pub con_in: *mut SimpleTextInput,
    pub con_out_handle: Handle,
    pub con_out: *mut SimpleTextOutput,
    pub std_err_handle: Handle,
    pub std_err: usize,
    pub runtime: *const RuntimeServices,
    pub boot: *const BootServices,
}

#[repr(C)]
pub struct BootServices {
    pub header: [u64; 3],
    pub priority: [usize; 2],
    pub allocate_pages: unsafe extern "efiapi" fn(u32, u32, usize, *mut usize) -> Status,
    pub free_pages: unsafe extern "efiapi" fn(usize, usize) -> Status,
    pub get_memory_map:
        unsafe extern "efiapi" fn(*mut usize, usize, *mut usize, *mut usize, *mut u32) -> Status,
    pub allocate_pool: usize,
    pub free_pool: unsafe extern "efiapi" fn(*mut c_void) -> Status,
    pub events_and_protocols: [usize; 9],
    pub handle_protocol: unsafe extern "efiapi" fn(Handle, &Guid, *mut *mut c_void) -> Status,
    pub reserved_and_locate: [usize; 5],
    pub load_image: unsafe extern "efiapi" fn(
        u8,
        Handle,
        *const u8,
        *const c_void,
        usize,
        *mut Handle,
    ) -> Status,
    pub start_image: unsafe extern "efiapi" fn(Handle, *mut usize, *mut *mut u16) -> Status,
    pub exit: usize,
    pub unload_image: unsafe extern "efiapi" fn(Handle) -> Status,
    pub exit_boot_services: unsafe extern "efiapi" fn(Handle, usize) -> Status,
    pub monotonic: usize,
    pub stall: unsafe extern "efiapi" fn(usize) -> Status,
    pub set_watchdog_timer: unsafe extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    pub connect_controller:
        unsafe extern "efiapi" fn(Handle, *const Handle, *const c_void, u8) -> Status,
    pub controllers_and_protocols: [usize; 5],
    pub locate_handle_buffer: unsafe extern "efiapi" fn(
        u32,
        *const Guid,
        *const c_void,
        *mut usize,
        *mut *mut Handle,
    ) -> Status,
    pub locate_protocol: unsafe extern "efiapi" fn(&Guid, usize, *mut *mut Graphics) -> Status,
}

const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(SystemTable, con_in) == 48);
    assert!(offset_of!(SystemTable, con_out) == 64);
    assert!(offset_of!(SystemTable, runtime) == 88);
    assert!(offset_of!(SystemTable, boot) == 96);
    assert!(offset_of!(RuntimeServices, reset_system) == 104);
    assert!(offset_of!(BootServices, allocate_pages) == 40);
    assert!(offset_of!(BootServices, free_pages) == 48);
    assert!(offset_of!(BootServices, get_memory_map) == 56);
    assert!(offset_of!(BootServices, free_pool) == 72);
    assert!(offset_of!(BootServices, handle_protocol) == 152);
    assert!(offset_of!(BootServices, load_image) == 200);
    assert!(offset_of!(BootServices, start_image) == 208);
    assert!(offset_of!(BootServices, exit_boot_services) == 232);
    assert!(offset_of!(BootServices, stall) == 248);
    assert!(offset_of!(BootServices, set_watchdog_timer) == 256);
    assert!(offset_of!(BootServices, connect_controller) == 264);
    assert!(offset_of!(BootServices, locate_handle_buffer) == 312);
    assert!(offset_of!(BootServices, locate_protocol) == 320);
};

#[repr(C)]
pub struct LoadedImage {
    pub revision: u32,
    pub parent: Handle,
    pub system: usize,
    pub device: Handle,
    pub path: usize,
    pub reserved: usize,
    pub options_len: u32,
    pub options: usize,
    pub base: usize,
    pub size: usize,
}

#[repr(C)]
pub struct Graphics {
    pub query:
        unsafe extern "efiapi" fn(*mut Graphics, u32, *mut usize, *mut *mut ModeInfo) -> Status,
    pub set: unsafe extern "efiapi" fn(*mut Graphics, u32) -> Status,
    pub blit: usize,
    pub mode: *const Mode,
}

#[repr(C)]
pub struct Mode {
    pub count: u32,
    pub number: u32,
    pub info: *const ModeInfo,
    pub info_len: usize,
    pub framebuffer: usize,
    pub capacity: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ModeInfo {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub masks: [u32; 4],
    pub stride: u32,
}

#[repr(C)]
pub struct FileSystem {
    pub revision: u64,
    pub open_volume: unsafe extern "efiapi" fn(*mut Self, *mut *mut File) -> Status,
}

#[repr(C)]
pub struct File {
    pub revision: u64,
    pub open: unsafe extern "efiapi" fn(*mut Self, *mut *mut Self, *const u16, u64, u64) -> Status,
    pub close: unsafe extern "efiapi" fn(*mut Self) -> Status,
    pub delete: usize,
    pub read: unsafe extern "efiapi" fn(*mut Self, *mut usize, *mut c_void) -> Status,
}

pub struct OpenFile(*mut File);

impl Drop for OpenFile {
    fn drop(&mut self) {
        unsafe {
            ((*self.0).close)(self.0);
        }
    }
}

impl OpenFile {
    pub unsafe fn open_root(bs: &BootServices, device: Handle) -> Option<Self> {
        let mut raw = null_mut();
        if (bs.handle_protocol)(device, &SIMPLE_FS_GUID, &mut raw) != 0 || raw.is_null() {
            return None;
        }
        let fs = raw.cast::<FileSystem>();
        let mut root = null_mut();
        if ((*fs).open_volume)(fs, &mut root) != 0 || root.is_null() {
            return None;
        }
        Some(Self(root))
    }

    pub fn open(&self, path: &str) -> Option<Self> {
        let mut name = [0u16; 96];
        if !path.is_ascii() || path.len() >= name.len() {
            return None;
        }
        for (c, b) in name.iter_mut().zip(path.bytes()) {
            *c = u16::from(b);
        }
        let mut file = null_mut();
        unsafe {
            if ((*self.0).open)(self.0, &mut file, name.as_ptr(), 1, 0) != 0 || file.is_null() {
                return None;
            }
            Some(Self(file))
        }
    }

    pub fn read_exact<'a>(&self, data: &'a mut [MaybeUninit<u8>]) -> Option<&'a [u8]> {
        let file = self.0;
        unsafe {
            let mut cursor = 0;
            while cursor < data.len() {
                let mut n = data.len() - cursor;
                if ((*file).read)(file, &mut n, data[cursor..].as_mut_ptr().cast()) != 0
                    || n == 0
                    || n > data.len() - cursor
                {
                    return None;
                }
                cursor += n;
            }
            Some(core::slice::from_raw_parts(
                data.as_ptr().cast(),
                data.len(),
            ))
        }
    }

    pub fn read_up_to(&self, data: &mut [u8]) -> usize {
        let file = self.0;
        let mut cursor = 0;
        unsafe {
            while cursor < data.len() {
                let mut n = data.len() - cursor;
                if ((*file).read)(file, &mut n, data[cursor..].as_mut_ptr().cast()) != 0 || n == 0 {
                    break;
                }
                cursor += n.min(data.len() - cursor);
            }
        }
        cursor
    }

    pub fn eof(&self) -> bool {
        let mut extra = 0u8;
        let mut count = 1;
        unsafe {
            ((*self.0).read)(self.0, &mut count, core::ptr::addr_of_mut!(extra).cast()) == 0
                && count == 0
        }
    }
}

pub unsafe fn setup_graphics(bs: &BootServices) -> Option<Video> {
    let mut g: *mut Graphics = null_mut();
    if (bs.locate_protocol)(&GOP_GUID, 0, &mut g) != 0 || g.is_null() || (*g).mode.is_null() {
        return None;
    }
    let mut best = CANDIDATE_MODES.len();
    let mut mode = 0;
    for n in 0..(*(*g).mode).count.min(1024) {
        let mut p: *mut ModeInfo = null_mut();
        let mut len = 0;
        if ((*g).query)(g, n, &mut len, &mut p) == 0 && !p.is_null() {
            if len < core::mem::size_of::<ModeInfo>() {
                (bs.free_pool)(p.cast());
                continue;
            }
            let current = *p;
            (bs.free_pool)(p.cast());
            if PixelFormat::from_gop(current.format, current.masks).is_some() {
                if let Some(rank) = CANDIDATE_MODES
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
    if best == CANDIDATE_MODES.len() || ((*g).set)(g, mode) != 0 {
        return None;
    }
    let m = (*g).mode.as_ref()?;
    if m.info_len < core::mem::size_of::<ModeInfo>() {
        return None;
    }
    let v = *m.info.as_ref()?;
    let format = PixelFormat::from_gop(v.format, v.masks)?;
    let size = (v.stride as usize)
        .checked_mul(v.height as usize)?
        .checked_mul(format.bytes())?;
    if size > m.capacity
        || m.framebuffer.checked_add(size)? > 1 << 40
        || v.stride < v.width
        || v.stride > 8192
        || m.framebuffer == 0
        || !m.framebuffer.is_multiple_of(4)
        || !CANDIDATE_MODES.contains(&(v.width, v.height))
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

pub unsafe fn reserve_below_4g(bs: &BootServices, mem_type: u32, pages: usize) -> Option<usize> {
    let mut address = 0xffff_ffffusize;
    if (bs.allocate_pages)(1, mem_type, pages, &mut address) != 0 {
        return None;
    }
    Some(address)
}

/// Appends a UEFI Media FilePath device path node to `vol_handle`'s DevicePath and executes it.
pub unsafe fn chainload_efi(
    bs: &BootServices,
    self_image: Handle,
    vol_handle: Handle,
    path: &str,
) -> bool {
    let mut raw = null_mut();
    if (bs.handle_protocol)(vol_handle, &DEVICE_PATH_GUID, &mut raw) != 0 || raw.is_null() {
        return false;
    }
    let mut buf = [0u8; 768];
    let mut pos = 0usize;
    let src = raw.cast::<u8>();
    loop {
        if pos + 4 > buf.len() {
            return false;
        }
        let kind = *src.add(pos);
        let sub = *src.add(pos + 1);
        let len = u16::from_le_bytes([*src.add(pos + 2), *src.add(pos + 3)]) as usize;
        if len < 4 || pos + len > buf.len() - 256 {
            return false;
        }
        if kind == 0x7f && sub == 0xff {
            break;
        }
        for i in 0..len {
            buf[pos + i] = *src.add(pos + i);
        }
        pos += len;
    }

    // Append Media File Path Node (Type 4, Subtype 4)
    let path_bytes = path.as_bytes();
    let node_len = 4 + (path_bytes.len() + 1) * 2;
    if pos + node_len + 4 > buf.len() {
        return false;
    }
    buf[pos] = 4;
    buf[pos + 1] = 4;
    buf[pos + 2..pos + 4].copy_from_slice(&(node_len as u16).to_le_bytes());
    pos += 4;
    for &b in path_bytes {
        buf[pos] = b;
        buf[pos + 1] = 0;
        pos += 2;
    }
    buf[pos] = 0;
    buf[pos + 1] = 0;
    pos += 2;

    // End of Hardware Device Path
    buf[pos] = 0x7f;
    buf[pos + 1] = 0xff;
    buf[pos + 2] = 4;
    buf[pos + 3] = 0;

    let mut child: Handle = 0;
    if (bs.load_image)(
        0,
        self_image,
        buf.as_ptr(),
        core::ptr::null(),
        0,
        &mut child,
    ) != 0
    {
        return false;
    }
    let status = (bs.start_image)(child, null_mut(), null_mut());
    status == 0
}

// --- Lightweight QEMU serial logger matching src/hal/io.rs ---

static EMULATED: AtomicBool = AtomicBool::new(false);

fn inb(port: u16) -> u8 {
    let v: u8;
    unsafe {
        asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack, preserves_flags));
    }
    v
}

fn outb(port: u16, v: u8) {
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags));
    }
}

fn outw(port: u16, v: u16) {
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags));
    }
}

pub fn serial_init_if_qemu() {
    let hypervisor = core::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
    if !hypervisor {
        return;
    }
    outw(0x510, 0);
    if [inb(0x511), inb(0x511), inb(0x511), inb(0x511)] != *b"QEMU" {
        return;
    }
    EMULATED.store(true, Ordering::Relaxed);
    for (offset, value) in [
        (1u16, 0u8),
        (3, 0x80),
        (0, 1),
        (1, 0),
        (3, 3),
        (2, 0xc7),
        (4, 0x0b),
    ] {
        outb(0x3f8 + offset, value);
    }
}

struct Serial;

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for b in text.bytes() {
            for _ in 0..65536 {
                if inb(0x3f8 + 5) & 32 != 0 {
                    break;
                }
            }
            outb(0x3f8, b);
        }
        Ok(())
    }
}

pub fn log_fmt(args: fmt::Arguments<'_>) {
    if !EMULATED.load(Ordering::Relaxed) {
        return;
    }
    let _ = Serial.write_fmt(args);
    let _ = Serial.write_str("\r\n");
}

pub fn qemu_power_off() {
    if EMULATED.load(Ordering::Relaxed) {
        outw(0x604, 0x2000);
        outw(0xb004, 0x2000);
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::uefi::log_fmt(core::format_args!($($arg)*)) };
}
