.text
.p2align 12
.globl interrupt_stubs
interrupt_stubs:
.macro vector number
    .if (\number != 8) && (\number != 10) && (\number != 11) && (\number != 12) && (\number != 13) && (\number != 14) && (\number != 17) && (\number != 21) && (\number != 29) && (\number != 30)
        push 0
    .endif
    push \number
    jmp dispatch
    .p2align 4, 0x90
.endm
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47
    vector \n
.endr

.globl unexpected_gate
unexpected_gate:
    push 0
    push 255
    jmp dispatch
.globl syscall_gate
syscall_gate:
    push 0
    push 128
dispatch:
    push rax
    mov rax,cr3
    cmp rax,[rip + gate_info]
    je 3f
    mov rax,[rip + gate_info]
    mov cr3,rax
3:
    pop rax
    jmp qword ptr [rip + gate_info + 8]

.globl return_gate
return_gate:
    mov cr3,r10
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rbp
    pop rbx
    pop rdx
    pop rcx
    pop rax
    add rsp,16
    iretq

.p2align 12,0x90
.globl gate_info
gate_info:
.globl kernel_dispatch
kernel_dispatch:
    cld
    cmp qword ptr [rsp],32
    jne 1f
    push rax
    inc qword ptr [rip + LUMEN_TICKS]
    mov al,0x20
    out 0x20,al
    pop rax
1:
    test byte ptr [rsp+24],3
    jnz from_user
    cmp qword ptr [rsp],32
    jne kernel_exception
    add rsp,16
    iretq
kernel_exception:
    mov rcx,rsp
    and rsp,-16
    sub rsp,32
    call fatal_interrupt
    ud2

from_user:
    push rax
    push rcx
    push rdx
    push rbx
    push rbp
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    mov rsi,rsp
    mov rdi,[rip + current_frame]
    mov ecx,22
    rep movsq
    fxsave64 [rdi]
    mov rsp,[rip + resume_stack]
    fxrstor64 [rsp]
    mov ax,16
    mov ds,ax
    mov es,ax
    mov fs,ax
    mov gs,ax
    add rsp,520
    pop r15
    pop r14
    pop r13
    pop r12
    pop rsi
    pop rdi
    pop rbp
    pop rbx
    ret

.globl enter_user
enter_user:
    push rbx
    push rbp
    push rdi
    push rsi
    push r12
    push r13
    push r14
    push r15
    sub rsp,520
    fxsave64 [rsp]
    mov [rip + resume_stack],rsp
    mov [rip + current_frame],rcx
    fxrstor64 [rcx+176]
    mov ax,0x1b
    mov ds,ax
    mov es,ax
    mov fs,ax
    mov gs,ax
    mov rsi,rcx
    mov r10,rdx

    mov ecx,0xc0000100
    cmp qword ptr [rsi+144],0x3b
    je 2f
    inc ecx
2:
    mov eax,[rsi+688]
    mov edx,[rsi+692]
    wrmsr
    lea rdi,[r9-176]
    mov ecx,22
    rep movsq
    lea rsp,[rdi-176]
    jmp r8

.bss
.p2align 3
resume_stack: .quad 0
current_frame: .quad 0
