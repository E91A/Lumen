.macro init_stack
    cli
    cld
    xorw %ax, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw $0x7c00, %sp
    movb %dl, 0x0540
    sti
.endm

.macro read_stage2 shift, failure
.Lread_chunk\@:
    movw %bp, %bx
    cmpw %cx, %bx
    jbe .Lread_blocks\@
    movw %cx, %bx

.Lread_blocks\@:
    movw %bx, 0x0502
    pushaw
    movw $0x0500, %si
    movb 0x0540, %dl
    movb $0x42, %ah
    int $0x13
    popaw
    jc .Lreduce_transfer\@
    cmpw %bx, 0x0502
    jne .Lreduce_transfer\@

    subw %bx, %cx
    jz .Lcheck_stage2\@
    addw %bx, 0x0508
    adcw $0, 0x050a
    adcl $0, 0x050c
    jc \failure
    shlw $(\shift - 4), %bx
    addw %bx, 0x0506
    jmp .Lread_chunk\@

.Lreduce_transfer\@:
    shrw %bp
    jnz .Lread_chunk\@
    jmp \failure

.Lcheck_stage2\@:
    cmpl $0x3253424c, 0x83f0
    jne \failure
    movzwl 0x0520, %eax
    shll $\shift, %eax
    subl $4096, %eax
    cmpl %eax, 0x83f4
    ja \failure
    movb 0x0540, %dl
.endm

.macro boot_error origin, medium, action
    movw $(0x7c00 + .Lerr_msg\@ - \origin), %si
    movw $0x0007, %bx
.Lprint_error\@:
    lodsb
    testb %al, %al
    jz .Lhalt\@
    movb $0x0e, %ah
    int $0x10
    jmp .Lprint_error\@
.Lhalt\@:
    cli
    hlt
    jmp .Lhalt\@

.Lerr_msg\@:
    .asciz "Lumen BIOS \medium \action error\r\n"
.endm
