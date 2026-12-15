use crate::{
    hal::{
        arena::{Arena, PAGE},
        io,
    },
    log,
};
use core::{
    arch::{asm, global_asm},
    mem::{offset_of, size_of},
};

global_asm!(include_str!("traps.S"));

#[repr(C, packed)]
struct Pointer {
    last: u16,
    base: u64,
}

impl Pointer {
    fn at<T>(base: usize) -> Self {
        Self {
            last: (size_of::<T>() - 1) as u16,
            base: base as u64,
        }
    }
}

#[repr(C, packed)]
struct TaskState {
    reserved: u32,
    sp: [u64; 3],
    reserved2: u64,
    ist: [u64; 7],
    reserved3: u64,
    reserved4: u16,
    bitmap: u16,
}

const _: () = assert!(size_of::<TaskState>() == 104);

#[derive(Clone, Copy)]
#[repr(C)]
struct Gate {
    low: u16,
    selector: u16,
    ist: u8,
    access: u8,
    mid: u16,
    high: u32,
    reserved: u32,
}

impl Gate {
    fn at(handler: usize, user: bool, ist: u8) -> Self {
        Self {
            low: handler as u16,
            selector: 8,
            ist,
            access: if user { 0xee } else { 0x8e },
            mid: (handler >> 16) as u16,
            high: (handler >> 32) as u32,
            reserved: 0,
        }
    }
}

pub(super) const ENTRY: usize = 1 << 40;
pub(super) const CONFIG: usize = ENTRY + PAGE;
pub(super) const INTERRUPTS: usize = CONFIG + PAGE;
pub(super) const STACK_PAGES: usize = 4;
pub(super) const STACK: usize = INTERRUPTS + 2 * PAGE;
pub(super) const STACK_TOP: usize = STACK + STACK_PAGES * PAGE;
pub(super) const EMERGENCY: usize = STACK_TOP + PAGE;

type Gdt = [u64; 8];
type Idt = [Gate; 256];

#[repr(C)]
struct Config {
    root: u64,
    handler: u64,
    task: TaskState,
    segments: Gdt,
}

const _: () = {
    assert!(size_of::<Config>() <= PAGE);
    assert!(offset_of!(Config, handler) == 8);
    assert!(size_of::<Idt>() == PAGE);
};

extern "win64" {
    fn interrupt_stubs();

    fn syscall_gate();

    fn unexpected_gate();

    fn return_gate();

    fn gate_info();

    fn kernel_dispatch();
}

pub(super) struct Entry {
    pub code: usize,
    pub config: usize,
    pub interrupts: usize,
    pub stack: usize,
    pub emergency: usize,
}

fn mapped(handler: unsafe extern "win64" fn()) -> usize {
    let relative = handler as usize - interrupt_stubs as *const () as usize;
    assert!(relative < PAGE);
    ENTRY + relative
}

pub(super) fn return_address() -> usize {
    mapped(return_gate)
}

impl Entry {
    pub fn new(arena: &mut Arena, root: u64) -> Self {
        let code = interrupt_stubs as *const () as usize;
        assert!(code.is_multiple_of(PAGE));
        assert_eq!(gate_info as *const () as usize - code, PAGE);
        let config = arena.bytes(PAGE).as_mut_ptr().cast::<Config>();
        let interrupts = arena.bytes(PAGE).as_mut_ptr().cast::<Idt>();
        let stack = arena.bytes(STACK_PAGES * PAGE).as_mut_ptr() as usize;
        let emergency = arena.bytes(STACK_PAGES * PAGE).as_mut_ptr() as usize;
        let task = TaskState {
            reserved: 0,
            sp: [STACK_TOP as u64, 0, 0],
            reserved2: 0,
            ist: [(EMERGENCY + STACK_PAGES * PAGE) as u64, 0, 0, 0, 0, 0, 0],
            reserved3: 0,
            reserved4: 0,
            bitmap: size_of::<TaskState>() as u16,
        };
        let base = (CONFIG + offset_of!(Config, task)) as u64;
        let low = 103 | ((base & 0x00ff_ffff) << 16) | (0x89 << 40) | ((base & 0xff00_0000) << 32);
        let segments = [
            0,
            0x00af_9b00_0000_ffff,
            0x00cf_9300_0000_ffff,
            0x00cf_f300_0000_ffff,
            0x00af_fb00_0000_ffff,
            low,
            base >> 32,
            0x00cf_fb00_0000_ffff,
        ];
        let idt = unsafe {
            config.write(Config {
                root,
                handler: kernel_dispatch as *const () as u64,
                task,
                segments,
            });
            interrupts.write([Gate::at(mapped(unexpected_gate), false, 0); 256]);
            &mut *interrupts
        };
        for (vector, gate) in idt.iter_mut().enumerate().take(48) {
            *gate = Gate::at(ENTRY + 16 * vector, false, u8::from(vector == 8));
        }
        idt[0x80] = Gate::at(mapped(syscall_gate), true, 0);
        Self {
            code,
            config: config as usize,
            interrupts: interrupts as usize,
            stack,
            emergency,
        }
    }

    pub unsafe fn activate(&self) {
        let gdtr = Pointer::at::<Gdt>(CONFIG + offset_of!(Config, segments));
        let idtr = Pointer::at::<Idt>(INTERRUPTS);
        asm!(
            "lgdt [{gdtr}]", "push 8", "lea rax,[rip + 2f]", "push rax", "retfq",
            "2:", "mov ax,16", "mov ds,ax", "mov es,ax", "mov ss,ax",
            "xor eax,eax","mov fs,ax","mov gs,ax","lldt ax","mov ax,40","ltr ax",
            "lidt [{idtr}]",
            gdtr=in(reg) &gdtr,idtr=in(reg) &idtr,out("rax") _,
        );
    }
}

#[repr(C)]
struct Trap {
    vector: u64,
    error: u64,
    ip: u64,
    cs: u64,
    flags: u64,
}

#[no_mangle]
extern "win64" fn fatal_interrupt(trap: &Trap) -> ! {
    log!(
        "KERNEL FAULT vector={} err={:#x} rip={:#x} cr2={:#x}",
        trap.vector,
        trap.error,
        trap.ip,
        super::fault_address()
    );
    io::stop()
}
