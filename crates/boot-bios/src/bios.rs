use core::{
    arch::asm,
    fmt::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
};
use lumen_boot_common::{menu::MenuKey, PixelFormat, Region, Video, CANDIDATE_MODES};

const BIOS_CALL_ADDR: usize = 0x8400;
const CHAINLOAD_ADDR: usize = 0x8800;
pub const BOUNCE_ADDR: usize = 0x30000;
pub const BOUNCE_SEG: u16 = (BOUNCE_ADDR >> 4) as u16;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BiosRegs {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esi: u32,
    pub edi: u32,
    pub ebp: u32,
    pub ds: u16,
    pub es: u16,
    pub eflags: u32,
}

const _: () = assert!(core::mem::size_of::<BiosRegs>() == 36);

impl BiosRegs {
    pub fn carry(&self) -> bool {
        (self.eflags & 1) != 0
    }

    pub fn zero(&self) -> bool {
        (self.eflags & (1 << 6)) != 0
    }
}

pub unsafe fn call(int_no: u8, regs: &mut BiosRegs) {
    let f: unsafe extern "win64" fn(u8, *mut BiosRegs) = core::mem::transmute(BIOS_CALL_ADDR);
    f(int_no, regs as *mut BiosRegs);
}

pub unsafe fn chainload(drive: u8, si_offset: u16) -> ! {
    set_text_mode();
    let f: unsafe extern "win64" fn(u8, u16) -> ! = core::mem::transmute(CHAINLOAD_ADDR);
    f(drive, si_offset)
}

pub unsafe fn set_text_mode() {
    let mut regs = BiosRegs {
        eax: 0x0003,
        ..Default::default()
    };
    call(0x10, &mut regs);
}

pub unsafe fn render_vga_text(grid: &[[u8; 80]; 25], selected_row: Option<usize>) {
    let vga = 0x000b_8000 as *mut u16;
    for (row, line) in grid.iter().enumerate() {
        let attr: u16 = if selected_row == Some(row) {
            0x4f00
        } else if row == 1 {
            0x0e00
        } else {
            0x0700
        };
        for (col, &ch) in line.iter().enumerate() {
            vga.add(row * 80 + col).write_volatile(attr | u16::from(ch));
        }
    }
}

pub unsafe fn e820_memory_map() -> ([Region; 32], usize, usize) {
    let mut usable = [Region::default(); 32];
    let mut count = 0usize;
    let mut total_bytes: u64 = 0;
    let mut cont: u32 = 0;

    for _ in 0..128 {
        let buf = BOUNCE_ADDR as *mut u64;
        buf.write_volatile(0);
        buf.add(1).write_volatile(0);
        buf.add(2).write_volatile(1 << 32);

        let mut regs = BiosRegs {
            eax: 0xe820,
            ebx: cont,
            ecx: 24,
            edx: 0x534d_4150,
            es: BOUNCE_SEG,
            edi: 0,
            ..Default::default()
        };
        call(0x15, &mut regs);
        if regs.carry() || regs.eax != 0x534d_4150 || regs.ecx < 20 {
            break;
        }
        let base = buf.read_volatile();
        let len = buf.add(1).read_volatile();
        let descriptor = buf.add(2).read_volatile();
        let enabled = regs.ecx < 24 || descriptor & (1 << 32) != 0;
        if enabled && len > 0 && descriptor as u32 == 1 {
            total_bytes = total_bytes.saturating_add(len);

            if base < (1u64 << 32) {
                let end = base.saturating_add(len).min(1u64 << 32);
                if end > base && count < usable.len() {
                    usable[count] = Region {
                        base: base as usize,
                        bytes: (end - base) as usize,
                    };
                    count += 1;
                }
            }
        }
        cont = regs.ebx;
        if cont == 0 {
            break;
        }
    }
    let mib = ((total_bytes / 1024).saturating_add(512) / 1024) as usize;
    (usable, count, mib)
}

pub unsafe fn setup_vbe() -> Option<Video> {
    let buf = BOUNCE_ADDR as *mut u8;
    buf.write_bytes(0, 512);
    core::ptr::copy_nonoverlapping(b"VBE2".as_ptr(), buf, 4);

    let mut regs = BiosRegs {
        eax: 0x4f00,
        es: BOUNCE_SEG,
        edi: 0,
        ..Default::default()
    };
    call(0x10, &mut regs);
    if (regs.eax & 0xffff) != 0x004f {
        return None;
    }
    let sig = core::slice::from_raw_parts(buf, 4);
    if sig != b"VESA" {
        return None;
    }
    let mode_off = u16::from_le_bytes([*buf.add(14), *buf.add(15)]) as usize;
    let mode_seg = u16::from_le_bytes([*buf.add(16), *buf.add(17)]) as usize;
    let mode_ptr = ((mode_seg << 4) + mode_off) as *const u16;
    if mode_ptr.is_null() {
        return None;
    }

    let mut modes = [0u16; 128];
    let mut mcount = 0usize;
    while mcount < modes.len() {
        let m = mode_ptr.add(mcount).read_unaligned();
        if m == 0xffff {
            break;
        }
        modes[mcount] = m;
        mcount += 1;
    }

    let mut best_rank = CANDIDATE_MODES.len();
    let mut best_mode: Option<(u16, Video)> = None;

    for &m in &modes[..mcount] {
        buf.write_bytes(0, 256);
        let mut q = BiosRegs {
            eax: 0x4f01,
            ecx: u32::from(m),
            es: BOUNCE_SEG,
            edi: 0,
            ..Default::default()
        };
        call(0x10, &mut q);
        if (q.eax & 0xffff) != 0x004f {
            continue;
        }
        let info = core::slice::from_raw_parts(buf, 256);
        let attrs = u16::from_le_bytes([info[0], info[1]]);

        if (attrs & 0x0091) != 0x0091 {
            continue;
        }
        let memory_model = info[27];
        if memory_model != 6 {
            continue;
        }
        let width = u16::from_le_bytes([info[18], info[19]]) as u32;
        let height = u16::from_le_bytes([info[20], info[21]]) as u32;
        let Some(rank) = CANDIDATE_MODES.iter().position(|&s| s == (width, height)) else {
            continue;
        };
        let bpp = info[25];
        let Some(format) = PixelFormat::from_vbe(
            bpp, info[31], info[32], info[33], info[34], info[35], info[36],
        ) else {
            continue;
        };
        let fb = u32::from_le_bytes([info[40], info[41], info[42], info[43]]) as usize;
        if fb == 0 || !fb.is_multiple_of(4) {
            continue;
        }
        let lin_pitch = u16::from_le_bytes([info[50], info[51]]) as usize;
        let std_pitch = u16::from_le_bytes([info[16], info[17]]) as usize;
        let pitch_bytes = if lin_pitch != 0 { lin_pitch } else { std_pitch };
        let px_bytes = format.bytes();
        if !pitch_bytes.is_multiple_of(px_bytes) {
            continue;
        }
        let stride = pitch_bytes / px_bytes;
        if stride < width as usize
            || stride > 8192
            || fb + pitch_bytes * height as usize > 1usize << 32
        {
            continue;
        }

        let better = match best_mode {
            None => true,
            Some((_, prev)) => {
                rank < best_rank || (rank == best_rank && format.bytes() > prev.format.bytes())
            }
        };
        if better {
            best_rank = rank;
            best_mode = Some((
                m,
                Video {
                    address: fb,
                    width: width as usize,
                    height: height as usize,
                    stride,
                    format,
                },
            ));
            if rank == 0 && px_bytes == 4 {
                break;
            }
        }
    }

    let (mode, video) = best_mode?;
    let mut set = BiosRegs {
        eax: 0x4f02,
        ebx: u32::from(mode) | 0x4000,
        ..Default::default()
    };
    call(0x10, &mut set);
    if (set.eax & 0xffff) != 0x004f {
        return None;
    }
    Some(video)
}

pub unsafe fn key_pending(wait_for_irq: bool) -> bool {
    let mut peek = BiosRegs {
        eax: 0x0100,
        ..Default::default()
    };
    let operation = if wait_for_irq { 0 } else { 0x16 };
    call(operation, &mut peek);
    !peek.zero()
}

pub unsafe fn read_key() -> MenuKey {
    let mut read = BiosRegs {
        eax: 0x0000,
        ..Default::default()
    };
    call(0x16, &mut read);
    let scancode = ((read.eax >> 8) & 0xff) as u8;
    let ascii = (read.eax & 0xff) as u8;
    match (scancode, ascii) {
        (0x48, _) => MenuKey::Up,
        (0x50, _) => MenuKey::Down,
        (0x3c, _) => MenuKey::F2,
        (0x01, _) | (_, 0x1b) => MenuKey::Escape,
        (_, 0x0d | 0x0a) => MenuKey::Enter,
        (_, 0x20) => MenuKey::Space,
        (_, c) if (b'1'..=b'9').contains(&c) => MenuKey::Digit(c - b'0'),
        _ => MenuKey::Other,
    }
}

pub unsafe fn ticks() -> u32 {
    (0x046c as *const u32).read_volatile()
}

pub unsafe fn reboot() -> ! {
    outb(0x64, 0xfe);
    outb(0xcf9, 0x06);
    loop {
        asm!("cli", "hlt", options(nomem, nostack));
    }
}

pub unsafe fn shutdown() -> ! {
    if EMULATED.load(Ordering::Relaxed) {
        outw(0x604, 0x2000);
        outw(0xb004, 0x2000);
    }

    let mut connect = BiosRegs {
        eax: 0x5301,
        ebx: 0,
        ..Default::default()
    };
    call(0x15, &mut connect);
    let mut ver = BiosRegs {
        eax: 0x530e,
        ebx: 0,
        ecx: 0x0102,
        ..Default::default()
    };
    call(0x15, &mut ver);
    let mut off = BiosRegs {
        eax: 0x5307,
        ebx: 0x0001,
        ecx: 0x0003,
        ..Default::default()
    };
    call(0x15, &mut off);
    loop {
        asm!("cli", "hlt", options(nomem, nostack));
    }
}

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

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::bios::log_fmt(core::format_args!($($arg)*)) };
}
