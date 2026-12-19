use crate::record::Record;

pub const BOOT_MAGIC: [u8; 8] = *b"LUMENB02";
pub const KERNEL_MAGIC: [u8; 8] = *b"LUMENK01";
pub const ABI_VERSION: u32 = 2;

pub const BOOT_BANKS: usize = 5;
pub const EXTRA_BANKS: usize = 8;
pub const MAX_BANKS: usize = BOOT_BANKS + EXTRA_BANKS;
pub const STACK_PAGES: usize = 512;
pub const PAGE: usize = 4096;
pub const FIXED_PAGES: usize = 2 + STACK_PAGES;

pub const FLAG_FORCE_LIVE: u32 = 1 << 0;
pub const FLAG_SAFE_VIDEO: u32 = 1 << 1;
pub const FLAG_FRENCH_KBD: u32 = 1 << 2;
pub const FLAG_DIAGNOSTICS: u32 = 1 << 3;

pub const CANDIDATE_MODES: [(u32, u32); 10] = [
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

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firmware {
    Uefi = 1,
    Bios = 2,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Bgrx = 0,
    Rgbx = 1,
    Bgr24 = 2,
    Rgb24 = 3,
    Rgb565 = 4,
    Rgb555 = 5,
    Rgb332 = 6,
}

impl PixelFormat {
    pub fn from_gop(code: u32, masks: [u32; 4]) -> Option<Self> {
        Some(match (code, masks) {
            (0, _) => Self::Rgbx,
            (1, _) => Self::Bgrx,
            (2, [0xe0, 0x1c, 3, 0]) => Self::Rgb332,
            (2, [0xf800, 0x07e0, 0x001f, 0]) => Self::Rgb565,
            (2, [0x7c00, 0x03e0, 0x001f, 0 | 0x8000]) => Self::Rgb555,
            (2, [0xff0000, 0x00ff00, 0xff, 0]) => Self::Bgr24,
            (2, [0xff, 0x00ff00, 0xff0000, 0]) => Self::Rgb24,
            (2, [0xff0000, 0x00ff00, 0xff, 0xff000000]) => Self::Bgrx,
            (2, [0xff, 0x00ff00, 0xff0000, 0xff000000]) => Self::Rgbx,
            _ => return None,
        })
    }

    pub fn from_vbe(
        bpp: u8,
        r_size: u8,
        r_pos: u8,
        g_size: u8,
        g_pos: u8,
        b_size: u8,
        b_pos: u8,
    ) -> Option<Self> {
        Some(match (bpp, r_size, r_pos, g_size, g_pos, b_size, b_pos) {
            (32, 8, 16, 8, 8, 8, 0) => Self::Bgrx,
            (32, 8, 0, 8, 8, 8, 16) => Self::Rgbx,
            (24, 8, 16, 8, 8, 8, 0) => Self::Bgr24,
            (24, 8, 0, 8, 8, 8, 16) => Self::Rgb24,
            (16, 5, 11, 6, 5, 5, 0) => Self::Rgb565,
            (15 | 16, 5, 10, 5, 5, 5, 0) => Self::Rgb555,
            (8, 3, 5, 3, 2, 2, 0) => Self::Rgb332,
            _ => return None,
        })
    }

    pub const fn bytes(self) -> usize {
        match self {
            Self::Bgrx | Self::Rgbx => 4,
            Self::Bgr24 | Self::Rgb24 => 3,
            Self::Rgb565 | Self::Rgb555 => 2,
            Self::Rgb332 => 1,
        }
    }

    pub fn packed(self, pixel: u32, x: usize, y: usize) -> u32 {
        let r = (pixel >> 16) & 255;
        let g = (pixel >> 8) & 255;
        let b = pixel & 255;
        match self {
            Self::Bgrx | Self::Bgr24 => pixel & 0x00ff_ffff,
            Self::Rgbx | Self::Rgb24 => pixel.swap_bytes() >> 8,
            Self::Rgb565 => ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3),
            Self::Rgb555 => ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3),
            Self::Rgb332 => {
                let threshold =
                    [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]][y & 3][x & 3];
                let level = |n: u32, steps: u32| (n * steps + threshold * 16) / 255;
                (level(r, 7) << 5) | (level(g, 7) << 2) | level(b, 3)
            }
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Region {
    pub base: usize,
    pub bytes: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Video {
    pub address: usize,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub format: PixelFormat,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Boot {
    pub magic: [u8; 8],
    pub firmware: Firmware,
    pub _pad0: [u8; 3],
    pub flags: u32,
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

impl Boot {
    pub const fn has_flag(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KernelHeader {
    pub magic: [u8; 8],
    pub abi_version: u32,
    pub boot_size: u32,
    pub entry: unsafe extern "win64" fn(&'static Boot) -> !,
}

const _: () = assert!(core::mem::size_of::<Boot>() <= PAGE);
const _: () = assert!(core::mem::size_of::<KernelHeader>() == 24);
