.section .stub,"ax"
.code16

_start:
    cli
    cld
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw $0x7b00, %sp

    movb %dl, 0x0540
    movb %dh, 0x0541
    movl %esi, 0x0548
    movl %edi, 0x054c

    movw $0x2401, %ax
    int $0x15
    inb $0x92, %al
    orb $0x02, %al
    andb $0xfe, %al
    outb %al, $0x92

    movl $0x80000000, %eax
    cpuid
    cmpl $0x80000001, %eax
    jb no_long_mode
    movl $0x80000001, %eax
    cpuid
    andl $0x20100000, %edx
    cmpl $0x20100000, %edx
    jne no_long_mode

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

    movl $0x48000, %edi
    xorl %eax, %eax
    movl $2048, %ecx
    rep stosl
    movl $0x49003, 0x48000
    movl $0x4a003, 0x49000
    movl $0x4b003, 0x49008
    movl $0x4c003, 0x49010
    movl $0x4d003, 0x49018

    movl $0x83, %eax
    xorl %edx, %edx
fill_pd:
    movl %eax, (%edi)
    movl %edx, 4(%edi)
    addl $8, %edi
    addl $0x00200000, %eax
    jnc fill_pd

    movl %cr4, %eax
    orl $0x00000620, %eax
    movl %eax, %cr4
    movl $0x48000, %eax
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

    movl $0x9000, %ebx
    movl 0x83f4, %edx
    cmpl $0x200, %edx
    jb invalid_image
    cmpl $0x3f000, %edx
    ja invalid_image
    cmpw $0x5a4d, (%rbx)
    jne invalid_image
    movl 0x3c(%rbx), %eax
    leal -88(%rdx), %ecx
    cmpl %ecx, %eax
    ja invalid_image
    leaq (%rbx, %rax), %r8
    cmpl $0x4550, (%r8)
    jne invalid_image
    cmpw $0x8664, 4(%r8)
    jne invalid_image
    movzwl 6(%r8), %r9d
    testl %r9d, %r9d
    jz invalid_image
    movzwl 20(%r8), %eax
    cmpl $64, %eax
    jb invalid_image
    leaq 24(%r8), %r10
    leaq (%r10, %rax), %r11

    cmpw $0x020b, (%r10)
    jne invalid_image
    movl 16(%r10), %r12d
    movl $0x200000, %r13d
    cmpq %r13, 24(%r10)
    jne invalid_image
    movl 56(%r10), %r15d
    cmpl $0x200000, %r15d
    ja invalid_image
    testl $4095, %r15d
    jnz invalid_image
    movl 60(%r10), %r14d
    cmpl %edx, %r14d
    ja invalid_image
    cmpl %r15d, %r14d
    ja invalid_image
    testl $7, %r14d
    jnz invalid_image
    imull $40, %r9d, %eax
    addq %r11, %rax
    subq %rbx, %rax
    cmpq %r14, %rax
    ja invalid_image

    xorl %ebp, %ebp
    movq %rbx, %rsi
    movq %r13, %rdi
    movl %r14d, %ecx
    shrl $3, %ecx
    rep movsq

load_section:
    movl 12(%r11), %r8d
    testl $4095, %r8d
    jnz invalid_image
    cmpl %r14d, %r8d
    jb invalid_image
    cmpl %r15d, %r8d
    ja invalid_image
    movl %r15d, %eax
    subl %r8d, %eax
    cmpl %eax, 8(%r11)
    ja invalid_image
    movl 16(%r11), %r10d
    cmpl %eax, %r10d
    ja invalid_image
    testl $7, %r10d
    jnz invalid_image
    movl 20(%r11), %esi
    leaq (%rsi, %r10), %rax
    cmpq %rdx, %rax
    ja invalid_image
    addq %rbx, %rsi

    movl %r8d, %ecx
    subl %r14d, %ecx
    shrl $3, %ecx
    xorl %eax, %eax
    rep stosq
    movl %r10d, %ecx
    shrl $3, %ecx
    rep movsq
    leal (%r8, %r10), %r14d

    cmpl %r8d, %r12d
    jb next_section
    cmpl %r14d, %r12d
    jae next_section
    testl $0x20000000, 36(%r11)
    jz invalid_image
    leaq (%r13, %r12), %rbp
next_section:
    addq $40, %r11
    decl %r9d
    jnz load_section

    testq %rbp, %rbp
    jz invalid_image
    movl %r15d, %ecx
    subl %r14d, %ecx
    shrl $3, %ecx
    xorl %eax, %eax
    rep stosq

    movzbl 0x0540, %ecx
    movzbl 0x0541, %edx
    movq 0x0548, %r8
    movl $0x8400, %r9d
    subq $32, %rsp
    call *%rbp
invalid_image:
    cli
    hlt
    jmp invalid_image

.p2align 3
gdt64:
    .quad 0x0000000000000000
    .quad 0x00cf9a000000ffff
    .quad 0x00cf92000000ffff
    .quad 0x00af9a000000ffff
    .quad 0x00cf92000000ffff
    .quad 0x00009a000000ffff
    .quad 0x000092000000ffff
gdt64_end:

gdt64_desc:
    .word gdt64_end - gdt64 - 1
    .long 0x8000 + gdt64 - _start

real_idtr:
    .word 0x03ff
    .long 0x00000000

.org 0x3f0
    .ascii "LBS2"
    .long 0
    .quad 0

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

    movb %cl, 0x0544
    movq %rsp, 0x0590
    movq %rdx, 0x0598

    movq %rdx, %rsi
    movq $0x0560, %rdi
    movl $9, %ecx
    rep movsl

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

    cmpb $0xff, 0x0544
    je cl_rm16
    movl %ss:0x0560, %eax
    movl %ss:0x0564, %ebx
    movl %ss:0x0568, %ecx
    movl %ss:0x056c, %edx
    movl %ss:0x0570, %esi
    movl %ss:0x0574, %edi
    movl %ss:0x0578, %ebp
    movw %ss:0x057e, %es
    movw %ss:0x057c, %ds

    cmpb $0x13, %ss:0x0544
    je interrupt_disk
    cmpb $0x10, %ss:0x0544
    je interrupt_video
    cmpb $0x15, %ss:0x0544
    je interrupt_system
    cmpb $0x16, %ss:0x0544
    je interrupt_keyboard
    sti
    int $0x16
    jnz interrupt_done
    sti
    hlt
    jmp interrupt_done
interrupt_disk:
    sti
    int $0x13
    jmp interrupt_done
interrupt_video:
    sti
    int $0x10
    jmp interrupt_done
interrupt_system:
    sti
    int $0x15
    jmp interrupt_done
interrupt_keyboard:
    sti
    int $0x16
interrupt_done:
    cli
    cld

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
    movl $0x48000, %eax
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

.org 0x800
.code64
chainload_real_mode:
    cli
    cld
    movb %cl, 0x0540
    movw %dx, 0x0542
    movb $0xff, 0x0544
    pushq $0x08
    pushq $(0x8000 + bc_pm32 - _start)
    lretq

.code16
cl_rm16:
    movw $0x7c00, %sp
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

.org 0x1000
