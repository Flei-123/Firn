.Lpanic_trace:
    push rbx
    push r12
    push r13
    push r14
    push r15
    push rbp
    mov rsi, qword ptr [rsp+48]
    lea rdi, [rsp+56]
    mov rdx, rbp
    call .Lstk_walk
    pop rbp
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.Lstk_walk:
    push rbp
    mov rbp, rsp
    sub rsp, 1280
    and rsp, -16
    mov qword ptr [rbp-8], rsi
    mov qword ptr [rbp-16], rdi
    mov qword ptr [rbp-24], rdx
    mov qword ptr [rbp-32], 0
    mov qword ptr [rbp-48], 0
.Lstk_pass:
    mov r12, qword ptr [rbp-8]
    mov r13, qword ptr [rbp-16]
    mov r14, qword ptr [rbp-24]
    mov qword ptr [rbp-40], 0
    mov qword ptr [rbp-56], 0
.Lstk_next:
    call .Lstk_find
    test eax, eax
    jz .Lstk_pass_end
    mov rax, qword ptr [rbp-96]
    mov qword ptr [rbp-112], rax
    mov rax, qword ptr [rbp-88]
    mov qword ptr [rbp-120], rax
    mov rax, qword ptr [rbp-104]
.Lstk_chain:
    test rax, rax
    jz .Lstk_physical
    mov qword ptr [rbp-128], rax
    lea rsi, [rip + .Lstk_ctx]
    lea rsi, [rsi+rax-1]
    # all four fields first: the emit below still needs this frame's line and file
    call .Lstk_uleb
    mov qword ptr [rbp-136], rax
    call .Lstk_uleb
    mov qword ptr [rbp-144], rax
    call .Lstk_uleb
    mov qword ptr [rbp-152], rax
    call .Lstk_uleb
    test rax, rax
    jz .Lstk_parent
    neg rax
    add rax, qword ptr [rbp-128]
.Lstk_parent:
    mov qword ptr [rbp-128], rax
    mov rax, qword ptr [rbp-144]
    call .Lstk_string
    call .Lstk_emit
    mov rax, qword ptr [rbp-136]
    mov qword ptr [rbp-112], rax
    mov rax, qword ptr [rbp-152]
    mov qword ptr [rbp-120], rax
    mov rax, qword ptr [rbp-128]
    jmp .Lstk_chain
.Lstk_physical:
    mov rdi, qword ptr [rbp-72]
    mov rsi, qword ptr [rbp-80]
    call .Lstk_emit
    mov rax, qword ptr [rbp-64]
    test rax, rax
    jnz .Lstk_frameless
    test r14, r14
    jz .Lstk_pass_end
    mov r12, qword ptr [r14+8]
    lea r13, [r14+16]
    mov r14, qword ptr [r14]
    jmp .Lstk_stepped
.Lstk_frameless:
    mov r12, qword ptr [r13+rax*8-8]
    lea r13, [r13+rax*8]
.Lstk_stepped:
    cmp qword ptr [rbp-40], 4194304
    jb .Lstk_next
.Lstk_pass_end:
    cmp qword ptr [rbp-32], 0
    jne .Lstk_done
    mov rax, qword ptr [rbp-40]
    mov qword ptr [rbp-48], rax
    mov qword ptr [rbp-32], 1
    jmp .Lstk_pass
.Lstk_done:
    mov rsp, rbp
    pop rbp
    ret
.Lstk_find:
    cmp r12, qword ptr [rbp-56]
    je .Lstk_hit
    lea rsi, [rip + .Lstk_table]
    lea r8, [rip + .Lstk_anchor]
    xor r9d, r9d
    xor r11d, r11d
.Lstk_record:
    call .Lstk_uleb
    test rax, rax
    jz .Lstk_miss
    add r8, rax
    call .Lstk_uleb
    mov rdi, rax
    test edi, 1
    jz .Lstk_no_header
    call .Lstk_uleb
    mov qword ptr [rbp-64], rax
    call .Lstk_uleb
    mov qword ptr [rbp-88], rax
    call .Lstk_uleb
    mov qword ptr [rbp-80], rax
    mov qword ptr [rbp-72], rsi
    add rsi, rax
    xor r9d, r9d
.Lstk_no_header:
    test edi, 8
    jz .Lstk_same_file
    call .Lstk_uleb
    mov qword ptr [rbp-88], rax
.Lstk_same_file:
    # r11: the context the last inlined record named
    test edi, 4
    jz .Lstk_no_reference
    call .Lstk_uleb
    mov rdx, rax
    shr rax, 1
    and rdx, 1
    neg rdx
    xor rax, rdx
    add r11, rax
.Lstk_no_reference:
    xor eax, eax
    test edi, 6
    cmovnz rax, r11
    mov qword ptr [rbp-104], rax
    shr rdi, 4
    mov rax, rdi
    shr rax, 1
    and rdi, 1
    neg rdi
    xor rax, rdi
    add r9, rax
    cmp r8, r12
    jb .Lstk_record
    ja .Lstk_miss
    mov qword ptr [rbp-96], r9
    mov qword ptr [rbp-56], r12
.Lstk_hit:
    mov eax, 1
    ret
.Lstk_miss:
    xor eax, eax
    ret
.Lstk_uleb:
    xor eax, eax
    xor ecx, ecx
.Lstk_uleb_more:
    movzx edx, byte ptr [rsi]
    inc rsi
    mov r10, rdx
    and edx, 127
    shl rdx, cl
    or rax, rdx
    add ecx, 7
    test r10, 128
    jnz .Lstk_uleb_more
    ret
.Lstk_string:
    lea rsi, [rip + .Lpanicstr]
    mov edi, dword ptr [rsi+rax*8]
    mov esi, dword ptr [rsi+rax*8+4]
    lea rax, [rip + .Lpanictext]
    add rdi, rax
    ret
.Lstk_emit:
    mov rax, qword ptr [rbp-40]
    inc qword ptr [rbp-40]
    cmp qword ptr [rbp-32], 0
    je .Lstk_emit_done
    cmp rax, 24
    jb .Lstk_line
    mov rcx, qword ptr [rbp-48]
    sub rcx, 8
    cmp rax, rcx
    jge .Lstk_line
    cmp rax, 24
    jne .Lstk_emit_done
    lea rbx, [rsp+8]
    mov eax, 6
    call .Lpanic_text
    mov rax, qword ptr [rbp-48]
    sub rax, 32
    mov r15, 1
    call .Lpanic_i64_dec
    mov eax, 7
    call .Lpanic_text
    jmp .Lstk_write
.Lstk_line:
    mov r10, rdi
    mov r11, rsi
    lea rbx, [rsp+8]
    mov eax, 4
    push r10
    push r11
    call .Lpanic_text
    pop rcx
    pop rsi
    cmp rcx, 300
    jbe .Lstk_name_fits
    mov rcx, 300
.Lstk_name_fits:
    mov rdi, rbx
    rep movsb
    mov rbx, rdi
    mov eax, 5
    call .Lpanic_text
    mov rax, qword ptr [rbp-120]
    call .Lstk_string
    cmp rsi, 500
    jbe .Lstk_file_fits
    add rdi, rsi
    sub rdi, 500
    mov rsi, 500
.Lstk_file_fits:
    mov rcx, rsi
    mov rsi, rdi
    mov rdi, rbx
    rep movsb
    mov rbx, rdi
    mov rax, qword ptr [rbp-112]
    mov r15, 1
    call .Lpanic_colon_dec
    mov byte ptr [rbx], 41
    mov byte ptr [rbx+1], 10
    add rbx, 2
.Lstk_write:
    mov rax, 1
    mov rdi, 2
    lea rsi, [rsp+8]
    mov rdx, rbx
    sub rdx, rsi
    syscall
.Lstk_emit_done:
    ret
