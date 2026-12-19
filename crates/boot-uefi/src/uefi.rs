use core::ffi::c_void;

pub type Handle = usize;
pub type Status = usize;

pub const ERROR: usize = 1 << 63;
pub const INVALID_PARAMETER: Status = ERROR | 2;
pub const UNSUPPORTED: Status = ERROR | 3;
pub const SECURITY_VIOLATION: Status = ERROR | 26;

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
    pub wait_for_key: Handle,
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
    pub create_event: unsafe extern "efiapi" fn(
        u32,
        usize,
        Option<unsafe extern "efiapi" fn(Handle, *mut c_void)>,
        *mut c_void,
        *mut Handle,
    ) -> Status,
    pub set_timer: unsafe extern "efiapi" fn(Handle, u32, u64) -> Status,
    pub wait_for_event: unsafe extern "efiapi" fn(usize, *const Handle, *mut usize) -> Status,
    pub signal_event: usize,
    pub close_event: unsafe extern "efiapi" fn(Handle) -> Status,
    pub events_and_protocols: [usize; 4],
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
    assert!(offset_of!(SimpleTextInput, wait_for_key) == 16);
    assert!(offset_of!(BootServices, create_event) == 80);
    assert!(offset_of!(BootServices, set_timer) == 88);
    assert!(offset_of!(BootServices, wait_for_event) == 96);
    assert!(offset_of!(BootServices, close_event) == 112);
    assert!(offset_of!(BootServices, handle_protocol) == 152);
    assert!(offset_of!(BootServices, load_image) == 200);
    assert!(offset_of!(BootServices, start_image) == 208);
    assert!(offset_of!(BootServices, unload_image) == 224);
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
