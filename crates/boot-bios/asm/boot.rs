#![no_std]

core::arch::global_asm!(
    include_str!("edd.S"),
    include_str!("mbr.S"),
    include_str!("cdboot.S"),
    include_str!("stub.S"),
    options(att_syntax)
);
