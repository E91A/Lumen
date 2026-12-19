.section .lboot,"ax"
.code16

// Lumen Legacy BIOS Stage 2 Bootstrap & Real-Mode Thunk (4096 bytes at 0x0000:0x8000).
//
// Memory map used by Stage 2:
//   0x0540 : boot_drive (u8), 0x0541 : is_cd (u8), 0x0542 : chain_si (u16)
//   0x0548 : boot_lba (u64)
//   0x0560 : BiosRegs scratch (36 bytes)
//   0x0590 : saved_rsp64 (u64), 0x0598 : saved_regs_ptr (u64)
//   0x1000..0x6FFF : 4-level identity page tables covering 0..4 GiB (2 MiB pages)
//   0x7000..0x7AFF : Real-mode stack
//   0x7C00..0x7DFF : Chainloaded VBR/MBR target area
//   0x8000..0x8FFF : This stub (bios_call @ 0x8400, chainload_real_mode @ 0x8800)
//   0x9000..       : Appended fixed-base PE32+ Stage 2 Rust binary (linked at 0x200000)

_start:
    cli
    cld
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw $0x7b00, %sp

    // Save boot parameters passed from Stage 1 MBR / El Torito
    movb %dl, 0x0540
    movb %dh, 0x0541
    movl %esi, 0x0548
    movl %edi, 0x054c

    // Enable A20 via BIOS INT 15h AX=2401h, then Fast A20 port 0x92
    movw $0x2401, %ax
    int $0x15
    inb $0x92, %al
    orb $0x02, %al
    andb $0xfe, %al
    outb %al, $0x92

    // Verify 64-bit Long Mode (bit 29) and NX (bit 20) via CPUID
    movl $0x80000000, %eax
    cpuid
    cmpl $0x80000001, %eax
    jb no_long_mode
    movl $0x80000001, %eax
    cpuid
    testl $(1 << 29), %edx
    jz no_long_mode
    testl $(1 << 20), %edx
    jz no_long_mode

    // Enter 32-bit protected mode
    cli
    lgdtl (0x8000 + gdt64_desc - _start)
    movl %cr0, %eax
    orl $0x00000001, %eax
    movl %eax, %cr0
    ljmp $0x08, $(0x8000 + pm32_init - _start)

no_long_mode:
    movw $(0x8000 + msg_no_lm - _start), %si
1:
    lodsb
    testb %al, %al
    jz 2f
    movb $0x0e, %ah
    movw $0x0007, %bx
    int $0x10
    jmp 1b
2:
    cli
    hlt
    jmp 2b

msg_no_lm:
    .asciz "Lumen requires a 64-bit CPU with NX support.\r\n"

.code32
pm32_init:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movl $0x7f000, %esp

    // Zero 0x1000..0x6FFF (6 pages = 24 KiB = 6144 dwords)
    movl $0x1000, %edi
    xorl %eax, %eax
    movl $6144, %ecx
    rep stosl

    // PML4[0] -> PDPT at 0x2000
    movl $0x2003, 0x1000
    // PDPT[0..4] -> 4 Page Directories at 0x3000..0x6000 (covers 0..4 GiB)
    movl $0x3003, 0x2000
    movl $0x4003, 0x2008
    movl $0x5003, 0x2010
    movl $0x6003, 0x2018

    // Fill 2048 2 MiB identity PDEs at 0x3000..0x6FFF
    movl $0x3000, %edi
    movl $0x00000083, %eax
    movl $2048, %ecx
fill_pd:
    movl %eax, (%edi)
    movl $0, 4(%edi)
    addl $0x00200000, %eax
    addl $8, %edi
    loop fill_pd

    // Enable PAE + SSE (OSFXSR | OSXMMEXCPT), load CR3, enable LME + NXE, enable PG + MP
    movl %cr4, %eax
    orl $0x00000620, %eax
    movl %eax, %cr4
    movl $0x1000, %eax
    movl %eax, %cr3
    movl $0xc0000080, %ecx
    rdmsr
    orl $0x00000900, %eax
    wrmsr
    movl %cr0, %eax
    orl $0x80000002, %eax
    andl $0xfffffff3, %eax
    movl %eax, %cr0

    ljmp $0x18, $(0x8000 + lm64_init - _start)

.code64
lm64_init:
    movw $0x20, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movq $0x7f000, %rsp

    // Load fixed-base PE32+ Stage 2 Rust image from 0x9000 into its ImageBase (0x200000)
    movq $0x9000, %rbx
    movl 0x3c(%rbx), %eax        // e_lfanew
    leaq (%rbx, %rax), %r8       // PE header ptr
    movzwl 6(%r8), %r9d          // NumberOfSections
    movzwl 20(%r8), %eax         // SizeOfOptionalHeader
    leaq 24(%r8), %r10           // OptionalHeader ptr
    leaq (%r10, %rax), %r11      // First section header ptr

    movl 16(%r10), %r12d         // AddressOfEntryPoint
    movq 24(%r10), %r13          // ImageBase (0x200000)
    movl 56(%r10), %ecx          // SizeOfImage
    movl 60(%r10), %r14d         // SizeOfHeaders

    // Zero ImageBase..ImageBase+SizeOfImage
    movq %r13, %rdi
    xorl %eax, %eax
    rep stosb

    // Copy PE headers
    movq %rbx, %rsi
    movq %r13, %rdi
    movl %r14d, %ecx
    rep movsb

    // Copy each PE section
sec_loop:
    testl %r9d, %r9d
    jz sec_done
    movl 16(%r11), %ecx          // SizeOfRawData
    testl %ecx, %ecx
    jz sec_next
    movl 20(%r11), %eax          // PointerToRawData
    leaq (%rbx, %rax), %rsi
    movl 12(%r11), %eax          // VirtualAddress
    leaq (%r13, %rax), %rdi
    rep movsb
sec_next:
    addq $40, %r11
    decl %r9d
    jmp sec_loop

sec_done:
    // Call stage2_main(boot_drive: u8 [rcx], is_cd: u8 [rdx], boot_lba: u64 [r8], bios_call: usize [r9])
    movzbl 0x0540, %ecx
    movzbl 0x0541, %edx
    movq 0x0548, %r8
    movq $0x8400, %r9
    leaq (%r13, %r12), %rax
    subq $32, %rsp               // 32B Win64 shadow; call pushes 8B so callee sees RSP%16 == 8
    call *%rax
    cli
    hlt
    jmp .

// Shared GDT + Real-mode IDTR placed cleanly before 0x83F0
.p2align 3
gdt64:
    .quad 0x0000000000000000     // 0x00: null
    .quad 0x00cf9a000000ffff     // 0x08: 32-bit code
    .quad 0x00cf92000000ffff     // 0x10: 32-bit data
    .quad 0x00af9a000000ffff     // 0x18: 64-bit code
    .quad 0x00cf92000000ffff     // 0x20: 64-bit data
    .quad 0x00009a000000ffff     // 0x28: 16-bit code
    .quad 0x000092000000ffff     // 0x30: 16-bit data
gdt64_end:

gdt64_desc:
    .word gdt64_end - gdt64 - 1
    .long 0x8000 + gdt64 - _start

real_idtr:
    .word 0x03ff
    .long 0x00000000

// Fixed metadata header at offset 0x3F0 (0x83F0)
.org 0x3f0
    .ascii "LBS2"
    .long 0                      // pe_size patched by tools/boot.py
    .quad 0

// ============================================================================
// bios_call(int_no: u8 [CL], regs: *mut BiosRegs [RDX]) at fixed address 0x8400
// ============================================================================
.org 0x400
.code64
bios_call:
    pushq %rbx
    pushq %rbp
    pushq %rdi
    pushq %rsi
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15

    cli
    cld
    // Patch INT imm8 operand FIRST before clobbering RCX
    movb %cl, (0x8000 + bc_int_num - _start)
    movq %rsp, 0x0590
    movq %rdx, 0x0598

    // Copy 36-byte BiosRegs from [RDX] -> 0x0560
    movq %rdx, %rsi
    movq $0x0560, %rdi
    movl $9, %ecx
    rep movsl

    // Transition 64-bit -> 32-bit compatibility mode via lretq
    pushq $0x08
    pushq $(0x8000 + bc_pm32 - _start)
    lretq

.code32
bc_pm32:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movl $0x7a00, %esp

    // Disable paging (CR0.PG), EFER.LME/NXE, CR4.PAE
    movl %cr0, %eax
    andl $0x7fffffff, %eax
    movl %eax, %cr0
    movl $0xc0000080, %ecx
    rdmsr
    andl $0xfffff6ff, %eax
    wrmsr
    movl %cr4, %eax
    andl $0xffffffdf, %eax
    movl %eax, %cr4

    // Jump to 16-bit protected mode
    ljmp $0x28, $(0x8000 + bc_pm16 - _start)

.code16
bc_pm16:
    movw $0x30, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movl %cr0, %eax
    andl $0xfffffffe, %eax
    movl %eax, %cr0
    ljmp $0x0000, $(0x8000 + bc_rm16 - _start)

bc_rm16:
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movw $0x7a00, %sp
    lidtl (0x8000 + real_idtr - _start)

    // Load BiosRegs from 0x0000:0x0560 (load DS last via SS: prefix)
    movl %ss:0x0560, %eax
    movl %ss:0x0564, %ebx
    movl %ss:0x0568, %ecx
    movl %ss:0x056c, %edx
    movl %ss:0x0570, %esi
    movl %ss:0x0574, %edi
    movl %ss:0x0578, %ebp
    movw %ss:0x057e, %es
    movw %ss:0x057c, %ds

    sti
    .byte 0xcd
bc_int_num:
    .byte 0x00
    cli
    cld

    // Save returned flags and registers back to 0x0000:0x0560 via SS: prefix (SS == 0)
    pushfl
    movl %eax, %ss:0x0560
    movl %ebx, %ss:0x0564
    movl %ecx, %ss:0x0568
    movl %edx, %ss:0x056c
    movl %esi, %ss:0x0570
    movl %edi, %ss:0x0574
    movl %ebp, %ss:0x0578
    movw %ds, %ss:0x057c
    movw %es, %ss:0x057e
    popl %eax
    movl %eax, %ss:0x0580

    // Re-enter 32-bit protected mode -> 64-bit long mode
    xorw %ax, %ax
    movw %ax, %ds
    lgdtl (0x8000 + gdt64_desc - _start)
    movl %cr0, %eax
    orl $0x00000001, %eax
    movl %eax, %cr0
    ljmp $0x08, $(0x8000 + bc_re32 - _start)

.code32
bc_re32:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movl %cr4, %eax
    orl $0x00000620, %eax
    movl %eax, %cr4
    movl $0x1000, %eax
    movl %eax, %cr3
    movl $0xc0000080, %ecx
    rdmsr
    orl $0x00000900, %eax
    wrmsr
    movl %cr0, %eax
    orl $0x80000002, %eax
    andl $0xfffffff3, %eax
    movl %eax, %cr0
    ljmp $0x18, $(0x8000 + bc_re64 - _start)

.code64
bc_re64:
    movw $0x20, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movq 0x0590, %rsp

    // Copy 36-byte BiosRegs from 0x0560 back to [saved_regs_ptr]
    movq $0x0560, %rsi
    movq 0x0598, %rdi
    movl $9, %ecx
    rep movsl

    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %rsi
    popq %rdi
    popq %rbp
    popq %rbx
    ret

// ============================================================================
// chainload_real_mode(drive: u8 [CL], si_offset: u16 [DX]) -> ! at 0x8800
// ============================================================================
.org 0x800
.code64
chainload_real_mode:
    cli
    cld
    movb %cl, 0x0540
    movw %dx, 0x0542
    pushq $0x08
    pushq $(0x8000 + cl_pm32 - _start)
    lretq

.code32
cl_pm32:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movl $0x7a00, %esp

    movl %cr0, %eax
    andl $0x7fffffff, %eax
    movl %eax, %cr0
    movl $0xc0000080, %ecx
    rdmsr
    andl $0xfffff6ff, %eax
    wrmsr
    movl %cr4, %eax
    andl $0xffffffdf, %eax
    movl %eax, %cr4
    ljmp $0x28, $(0x8000 + cl_pm16 - _start)

.code16
cl_pm16:
    movw $0x30, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movl %cr0, %eax
    andl $0xfffffffe, %eax
    movl %eax, %cr0
    ljmp $0x0000, $(0x8000 + cl_rm16 - _start)

cl_rm16:
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss
    movw $0x7c00, %sp
    lidtl (0x8000 + real_idtr - _start)

    xorl %eax, %eax
    xorl %ebx, %ebx
    xorl %ecx, %ecx
    xorl %edx, %edx
    xorl %esi, %esi
    xorl %edi, %edi
    xorl %ebp, %ebp
    movb 0x0540, %dl
    movw 0x0542, %si
    sti
    ljmp $0x0000, $0x7c00

// Pad stub to exact 4096 bytes so PE32+ Stage 2 begins at 0x9000.
.org 0x1000
