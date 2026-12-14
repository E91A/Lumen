use crate::{
    hal::{arena::Arena, io},
    log,
};
use core::{
    arch::{asm, global_asm},
    mem::size_of,
};

global_asm!(include_str!("traps.S"));

#[repr(C, packed)]
struct Pointer {
    last: u16,
    base: u64,
}

impl Pointer {
    fn to<T>(table: &T) -> Self {
        Self {
            last: (size_of::<T>() - 1) as u16,
            base: table as *const _ as u64,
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

unsafe fn store<T: 'static>(arena: &mut Arena, value: T) -> &'static mut T {
    assert!(core::mem::align_of::<T>() <= 4096);
    let dst = arena.bytes(size_of::<T>()).as_mut_ptr().cast::<T>();
    dst.write(value);
    &mut *dst
}

extern "win64" {
    fn interrupt_stubs();

    fn syscall_gate();

    fn unexpected_gate();
}

pub(super) unsafe fn install(arena: &mut Arena) {
    let stack = arena.bytes(64 * 1024);
    let emergency = arena.bytes(32 * 1024);
    let tss = store(
        arena,
        TaskState {
            reserved: 0,
            sp: [stack.as_ptr_range().end as u64, 0, 0],
            reserved2: 0,
            ist: [emergency.as_ptr_range().end as u64, 0, 0, 0, 0, 0, 0],

            reserved3: 0,
            reserved4: 0,
            bitmap: size_of::<TaskState>() as u16,
        },
    );
    let base = tss as *mut _ as u64;
    let low = 103 | ((base & 0x00ff_ffff) << 16) | (0x89 << 40) | ((base & 0xff00_0000) << 32);
    let gdt = store(
        arena,
        [
            0,
            0x00af_9a00_0000_ffff,
            0x00cf_9200_0000_ffff,
            0x00cf_f200_0000_ffff,
            0x00af_fa00_0000_ffff,
            low,
            base >> 32,
            0x00cf_fa00_0000_ffff,
        ],
    );
    let gdtr = Pointer::to(gdt);
    asm!(
        "lgdt [{gdtr}]", "push 8", "lea rax,[rip + 2f]", "push rax", "retfq",
        "2:", "mov ax,16", "mov ds,ax", "mov es,ax", "mov ss,ax",
        "xor eax,eax","mov fs,ax","mov gs,ax","lldt ax","mov ax,40","ltr ax",
        gdtr=in(reg) &gdtr,out("rax") _,
    );
    let idt = store(
        arena,
        [Gate::at(unexpected_gate as *const () as usize, false, 0); 256],
    );
    for (vector, gate) in idt.iter_mut().enumerate().take(48) {
        let handler = interrupt_stubs as *const () as usize + 16 * vector;
        *gate = Gate::at(handler, false, u8::from(vector == 8));
    }
    idt[0x80] = Gate::at(syscall_gate as *const () as usize, true, 0);
    let idtr = Pointer::to(idt);
    asm!("lidt [{}]",in(reg) &idtr,options(nostack));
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
