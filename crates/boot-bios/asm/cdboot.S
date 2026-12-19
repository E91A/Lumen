.section .cdboot,"ax"
.code16

cdboot_start:
    init_stack

    movw (0x7c00 + cdboot_desc_count - cdboot_start), %cx
    cmpw $2, %cx
    jbe cdboot_disk_error
    cmpw $128, %cx
    ja cdboot_disk_error
    movw %cx, 0x0520
    movw $16, 0x0500
    movl $0x08000000, 0x0504
    movl (0x7c00 + cdboot_desc_lba - cdboot_start), %eax
    movl %eax, 0x0508
    movl $0, 0x050c
    movl (0x7c00 + cdboot_esp_lba - cdboot_start), %eax
    movl %eax, 0x0548
    movw $16, %bp
    read_stage2 11, cdboot_disk_error
    movb $1, %dh
    movl 0x0548, %esi
    xorl %edi, %edi
    ljmp $0x0000, $0x8000

cdboot_disk_error:
    boot_error cdboot_start, CD, boot

.org 2032
    .ascii "LCDB"
cdboot_desc_lba:
    .long 24
cdboot_desc_count:
    .word 32
    .word 0
cdboot_esp_lba:
    .long 88
