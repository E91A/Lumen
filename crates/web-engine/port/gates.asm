OPTION CASEMAP:NONE
EXTERN __security_cookie:QWORD
PUBLIC __security_check_cookie
PUBLIC __chkstk
PUBLIC __GSHandlerCheck
PUBLIC __CxxFrameHandler3
PUBLIC __report_rangecheckfailure

.code
__security_check_cookie PROC
    cmp rcx, QWORD PTR [__security_cookie]
    jne invalid_stack
    ret
invalid_stack:
    ud2
__security_check_cookie ENDP

__GSHandlerCheck PROC

    ud2
__GSHandlerCheck ENDP

__CxxFrameHandler3 PROC
    ud2
__CxxFrameHandler3 ENDP

__report_rangecheckfailure PROC
    ud2
__report_rangecheckfailure ENDP

__chkstk PROC
    push r10
    push r11
    lea r10, [rsp + 24]
    mov r11, rax
more:
    cmp r11, 1000h
    jb tail_probe
    sub r10, 1000h
    test byte ptr [r10], 0
    sub r11, 1000h
    jmp more
tail_probe:
    sub r10, r11
    test byte ptr [r10], 0
    pop r11
    pop r10
    ret
__chkstk ENDP
END
