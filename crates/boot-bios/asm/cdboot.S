.section .lboot,"ax"
.code16

// Lumen Legacy BIOS El Torito No-Emulation CD Boot Image (2048 bytes).
// Loaded by BIOS at 0x0000:0x7C00 with DL = CD-ROM drive (e.g. 0xE0).
// Reads Stage 2 in 2048-byte CD blocks to 0x0000:0x8000 and hands off ESP CD LBA.

_start:
    cli
    cld
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw $0x7c00, %sp
    sti

    movb %dl, (0x7c00 + cd_drive - _start)

    // Copy stage2_cd_lba (u32) to 0x0520, esp_cd_lba (u32) to 0x0528 BEFORE loading Stage 2 at 0x8000!
    movl (0x7c00 + desc_stage2_lba - _start), %eax
    movl %eax, 0x0520
    movl $0, 0x0524
    movl (0x7c00 + desc_esp_lba - _start), %eax
    movl %eax, 0x0528
    movw (0x7c00 + desc_stage2_blocks - _start), %cx
    testw %cx, %cx
    jz cd_err

    // Destination segment starts at 0x0800 (physical 0x8000).
    movw $0x0800, %di

read_loop:
    movw %cx, %bx
    cmpw $8, %bx
    jbe 1f
    movw $8, %bx
1:
    // Build 16-byte DAP at 0x0500 (on El Torito CD, count & LBA are in 2048B blocks)
    movw $0x0010, 0x0500
    movw %bx, 0x0502
    movw $0x0000, 0x0504
    movw %di, 0x0506
    movl 0x0520, %eax
    movl %eax, 0x0508
    movl $0, 0x050c

    pushw %cx
    pushw %bx
    pushw %di
    movw $0x0500, %si
    movb (0x7c00 + cd_drive - _start), %dl
    movb $0x42, %ah
    int $0x13
    popw %di
    popw %bx
    popw %cx
    jc cd_err

    // Advance CD LBA by BX
    movzwl %bx, %eax
    addl %eax, 0x0520

    // Advance destination segment by BX * 128 (2048 / 16)
    movw %bx, %ax
    shlw $7, %ax
    addw %ax, %di

    subw %bx, %cx
    jnz read_loop

    // Hand off to Stage 2 at 0x0000:0x8000:
    // DL = CD drive, DH = 1 (CD-ROM 2048B sectors), ESI = esp_cd_lba, EDI = 0
    movb (0x7c00 + cd_drive - _start), %dl
    movb $1, %dh
    movl 0x0528, %esi
    xorl %edi, %edi
    ljmp $0x0000, $0x8000

cd_err:
    movw $(0x7c00 + err_msg - _start), %si
print_loop:
    lodsb
    testb %al, %al
    jz halt
    movb $0x0e, %ah
    movw $0x0007, %bx
    int $0x10
    jmp print_loop
halt:
    cli
    hlt
    jmp halt

cd_drive:
    .byte 0
err_msg:
    .asciz "Lumen BIOS CD boot error\r\n"

// Pad to fixed 16-byte descriptor at end of 2048-byte ISO sector (offset 2032..2048).
.org 2032
desc_magic:
    .ascii "LCDB"
desc_stage2_lba:
    .long 24
desc_stage2_blocks:
    .word 32
desc_reserved:
    .word 0
desc_esp_lba:
    .long 88
