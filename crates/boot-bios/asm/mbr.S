.section .mbr,"ax"
.code16

mbr_start:
    init_stack

    movb $0x41, %ah
    movw $0x55aa, %bx
    int $0x13
    jc mbr_disk_error
    cmpw $0xaa55, %bx
    jne mbr_disk_error
    testb $1, %cl
    jz mbr_disk_error

    movw (0x7c00 + mbr_desc_count - mbr_start), %cx
    cmpw $8, %cx
    jbe mbr_disk_error
    cmpw $512, %cx
    ja mbr_disk_error
    movw %cx, 0x0520
    movw $16, 0x0500
    movl $0x08000000, 0x0504
    movl (0x7c00 + mbr_desc_lba - mbr_start), %eax
    movl %eax, 0x0508
    movl (0x7c00 + mbr_desc_lba + 4 - mbr_start), %eax
    movl %eax, 0x050c
    movw $64, %bp
    read_stage2 9, mbr_disk_error
    xorb %dh, %dh
    movl (0x7c00 + mbr_desc_lba - mbr_start), %esi
    movl (0x7c00 + mbr_desc_lba + 4 - mbr_start), %edi
    ljmp $0x0000, $0x8000

mbr_disk_error:
    boot_error mbr_start, MBR, read

.org 426
    .ascii "LB"
mbr_desc_lba:
    .quad 34
mbr_desc_count:
    .word 128
    .ascii "LM"
