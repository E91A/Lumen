use super::{descriptors, paging::ProcessMap};

#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct Frame {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rbp: u64,
    pub rbx: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub vector: u64,
    pub error: u64,
    pub rip: u64,
    cs: u64,
    flags: u64,
    pub rsp: u64,
    ss: u64,
    pub(crate) fx: [u8; 512],
    pub thread: u64,
}

const _: () = {
    assert!(core::mem::offset_of!(Frame, vector) == 120);
    assert!(core::mem::offset_of!(Frame, fx) == 176);
    assert!(core::mem::offset_of!(Frame, thread) == 688);
    assert!(core::mem::size_of::<Frame>() == 704);
};

extern "win64" {
    fn enter_user(frame: *mut Frame, root: u64, gate: usize, stack: usize);
}

impl Frame {
    pub fn new(ip: u64, sp: u64, abi: lumen::compat::abi::Abi) -> Self {
        let mut frame: Self = unsafe { core::mem::zeroed() };
        frame.rip = ip;
        frame.rsp = sp;
        frame.cs = match abi {
            lumen::compat::abi::Abi::X64 => 0x23,
            lumen::compat::abi::Abi::X86 => 0x3b,
        };
        frame.ss = 0x1b;
        frame.flags = 0x202;
        let control: u16 = match abi {
            lumen::compat::abi::Abi::X86 => 0x027f,
            lumen::compat::abi::Abi::X64 => 0x037f,
        };
        frame.fx[..2].copy_from_slice(&control.to_le_bytes());
        frame.fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
        frame
    }

    pub unsafe fn resume(&mut self, map: &ProcessMap) {
        self.flags = (self.flags & 0xcd5) | 0x202;
        enter_user(
            self,
            map.address(),
            descriptors::return_address(),
            descriptors::STACK_TOP,
        );
    }
}
