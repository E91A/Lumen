.section .lboot,"ax"
.code16

// Lumen Legacy BIOS Stage 1 MBR (440 bytes, placed at LBA 0 bytes 0..440).
// Relocates itself from 0x0000:0x7C00 to 0x0000:0x0600, reads Stage 2 via
// INT 13h AH=42h LBA into 0x0000:0x8000, and jumps to 0x0000:0x8000.

_start:
    cli
    cld
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw $0x7c00, %sp
    sti

    // Relocate 512 bytes from 0x7C00 -> 0x0600 so 0x7C00 stays free for chainloading.
    movw $0x7c00, %si
    movw $0x0600, %di
    movw $256, %cx
    rep movsw
    ljmp $0x0000, $(0x0600 + relocated - _start)

relocated:
    movb %dl, (0x0600 + boot_drive - _start)

    // Check EDD INT 13h extensions support
    movb $0x41, %ah
    movw $0x55aa, %bx
    int $0x13
    jc disk_err
    cmpw $0xaa55, %bx
    jne disk_err

    // Copy stage2_lba (8 bytes) and stage2_sectors (2 bytes) into working vars at 0x0520
    movw (0x0600 + desc_lba - _start), %ax
    movw %ax, 0x0520
    movw (0x0600 + desc_lba + 2 - _start), %ax
    movw %ax, 0x0522
    movw (0x0600 + desc_lba + 4 - _start), %ax
    movw %ax, 0x0524
    movw (0x0600 + desc_lba + 6 - _start), %ax
    movw %ax, 0x0526
    movw (0x0600 + desc_sectors - _start), %cx
    testw %cx, %cx
    jz disk_err

    // Destination segment starts at 0x0800 (physical 0x8000).
    movw $0x0800, %di

read_loop:
    movw %cx, %bx
    cmpw $32, %bx
    jbe 1f
    movw $32, %bx
1:
    // Build 16-byte DAP at 0x0500
    movw $0x0010, 0x0500
    movw %bx, 0x0502
    movw $0x0000, 0x0504
    movw %di, 0x0506
    movw 0x0520, %ax
    movw %ax, 0x0508
    movw 0x0522, %ax
    movw %ax, 0x050a
    movw 0x0524, %ax
    movw %ax, 0x050c
    movw 0x0526, %ax
    movw %ax, 0x050e

    pushw %cx
    pushw %bx
    pushw %di
    movw $0x0500, %si
    movb (0x0600 + boot_drive - _start), %dl
    movb $0x42, %ah
    int $0x13
    popw %di
    popw %bx
    popw %cx
    jc disk_err

    // Advance LBA by BX (64-bit add)
    addw %bx, 0x0520
    adcw $0, 0x0522
    adcw $0, 0x0524
    adcw $0, 0x0526

    // Advance destination segment by BX * 32 (512 / 16)
    movw %bx, %ax
    shlw $5, %ax
    addw %ax, %di

    subw %bx, %cx
    jnz read_loop

    // Hand off to Stage 2 at 0x0000:0x8000:
    // DL = BIOS drive, DH = 0 (hard disk), ESI = stage2_lba low, EDI = stage2_lba high
    movb (0x0600 + boot_drive - _start), %dl
    xorb %dh, %dh
    movl (0x0600 + desc_lba - _start), %esi
    movl (0x0600 + desc_lba + 4 - _start), %edi
    ljmp $0x0000, $0x8000

disk_err:
    movw $(0x0600 + err_msg - _start), %si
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

boot_drive:
    .byte 0
err_msg:
    .asciz "Lumen BIOS MBR read error\r\n"

// Pad to fixed descriptor at offset 426..440 (total 440 bytes).
.org 426
desc_tag:
    .ascii "LB"
desc_lba:
    .quad 34
desc_sectors:
    .word 128
desc_magic:
    .ascii "LM"
