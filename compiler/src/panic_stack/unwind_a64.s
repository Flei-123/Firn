.Lpanic_a64_trace:
    stp x29, x30, [sp, #-96]!
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    mov x0, x30
    mov x1, x29
    mov x2, #0
    bl .Lstk_a64_walk
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp x29, x30, [sp], #96
    ret
.Lstk_a64_walk:
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #1184
    str x0, [sp]
    str x1, [sp, #8]
    str x2, [sp, #16]
    str xzr, [sp, #24]
    str xzr, [sp, #40]
.Lstk_a64_pass:
    ldr x20, [sp]
    ldr x21, [sp, #8]
    ldr x22, [sp, #16]
    str xzr, [sp, #32]
    str xzr, [sp, #48]
.Lstk_a64_next:
    bl .Lstk_a64_find
    cbz x0, .Lstk_a64_pass_end
    ldr x9, [sp, #88]
    str x9, [sp, #104]
    ldr x9, [sp, #80]
    str x9, [sp, #112]
    ldr x9, [sp, #96]
.Lstk_a64_chain:
    cbz x9, .Lstk_a64_physical
    str x9, [sp, #120]
    adrp x19, .Lstk_ctx
    add x19, x19, :lo12:.Lstk_ctx
    add x19, x19, x9
    sub x19, x19, #1
    // all four fields first: the emit below still needs this frame's line and file
    bl .Lstk_a64_uleb
    str x9, [sp, #136]
    bl .Lstk_a64_uleb
    str x9, [sp, #144]
    bl .Lstk_a64_uleb
    str x9, [sp, #152]
    bl .Lstk_a64_uleb
    cbz x9, .Lstk_a64_parent
    ldr x10, [sp, #120]
    sub x9, x10, x9
.Lstk_a64_parent:
    str x9, [sp, #120]
    ldr x0, [sp, #144]
    bl .Lstk_a64_string
    bl .Lstk_a64_emit
    ldr x9, [sp, #136]
    str x9, [sp, #104]
    ldr x9, [sp, #152]
    str x9, [sp, #112]
    ldr x9, [sp, #120]
    b .Lstk_a64_chain
.Lstk_a64_physical:
    ldr x0, [sp, #64]
    ldr x1, [sp, #72]
    bl .Lstk_a64_emit
    ldr x9, [sp, #56]
    cbnz x9, .Lstk_a64_frameless
    cbz x21, .Lstk_a64_pass_end
    ldr x20, [x21, #8]
    ldr x21, [x21]
    b .Lstk_a64_stepped
.Lstk_a64_frameless:
    mov x20, x22
.Lstk_a64_stepped:
    ldr x9, [sp, #32]
    lsr x9, x9, #22
    cbz x9, .Lstk_a64_next
.Lstk_a64_pass_end:
    ldr x9, [sp, #24]
    cbnz x9, .Lstk_a64_done
    ldr x9, [sp, #32]
    str x9, [sp, #40]
    mov x9, #1
    str x9, [sp, #24]
    b .Lstk_a64_pass
.Lstk_a64_done:
    add sp, sp, #1184
    ldp x29, x30, [sp], #16
    ret
.Lstk_a64_find:
    mov x14, x30
    ldr x9, [sp, #48]
    cmp x20, x9
    b.eq .Lstk_a64_hit
    adrp x19, .Lstk_table
    add x19, x19, :lo12:.Lstk_table
    adrp x13, .Lstk_anchor
    add x13, x13, :lo12:.Lstk_anchor
    mov x15, #0
    mov x16, #0
.Lstk_a64_record:
    bl .Lstk_a64_uleb
    cbz x9, .Lstk_a64_miss
    add x13, x13, x9
    bl .Lstk_a64_uleb
    mov x8, x9
    tbz x8, #0, .Lstk_a64_no_header
    bl .Lstk_a64_uleb
    str x9, [sp, #56]
    bl .Lstk_a64_uleb
    str x9, [sp, #80]
    bl .Lstk_a64_uleb
    str x9, [sp, #72]
    str x19, [sp, #64]
    add x19, x19, x9
    mov x15, #0
.Lstk_a64_no_header:
    tbz x8, #3, .Lstk_a64_same_file
    bl .Lstk_a64_uleb
    str x9, [sp, #80]
.Lstk_a64_same_file:
    // x16: the context the last inlined record named
    tbz x8, #2, .Lstk_a64_no_reference
    bl .Lstk_a64_uleb
    and x10, x9, #1
    neg x10, x10
    eor x9, x10, x9, lsr #1
    add x16, x16, x9
.Lstk_a64_no_reference:
    tst x8, #6
    csel x9, x16, xzr, ne
    str x9, [sp, #96]
    lsr x8, x8, #4
    and x9, x8, #1
    neg x9, x9
    lsr x10, x8, #1
    eor x9, x9, x10
    add x15, x15, x9
    cmp x13, x20
    b.lo .Lstk_a64_record
    b.hi .Lstk_a64_miss
    str x15, [sp, #88]
    str x20, [sp, #48]
.Lstk_a64_hit:
    mov x0, #1
    mov x30, x14
    ret
.Lstk_a64_miss:
    mov x0, #0
    mov x30, x14
    ret
.Lstk_a64_uleb:
    mov x9, #0
    mov x11, #0
.Lstk_a64_uleb_more:
    ldrb w10, [x19]
    add x19, x19, #1
    and x12, x10, #127
    lsl x12, x12, x11
    orr x9, x9, x12
    add x11, x11, #7
    tbnz w10, #7, .Lstk_a64_uleb_more
    ret
.Lstk_a64_string:
    adrp x9, .Lpanicstr
    add x9, x9, :lo12:.Lpanicstr
    add x9, x9, x0, lsl #3
    ldr w10, [x9]
    ldr w1, [x9, #4]
    adrp x0, .Lpanictext
    add x0, x0, :lo12:.Lpanictext
    add x0, x0, x10
    ret
.Lstk_a64_emit:
    str x30, [sp, #128]
    ldr x9, [sp, #32]
    add x10, x9, #1
    str x10, [sp, #32]
    ldr x10, [sp, #24]
    cbz x10, .Lstk_a64_emit_done
    cmp x9, #24
    b.lo .Lstk_a64_line
    ldr x10, [sp, #40]
    sub x10, x10, #8
    cmp x9, x10
    b.ge .Lstk_a64_line
    cmp x9, #24
    b.ne .Lstk_a64_emit_done
    add x25, sp, #176
    mov w0, #6
    bl .Lpanic_a64_text
    ldr x0, [sp, #40]
    sub x0, x0, #32
    mov x23, #1
    bl .Lpanic_a64_dec
    mov w0, #7
    bl .Lpanic_a64_text
    b .Lstk_a64_write
.Lstk_a64_line:
    mov x3, x0
    mov x4, x1
    add x25, sp, #176
    mov w0, #4
    bl .Lpanic_a64_text
    cmp x4, #300
    b.ls .Lstk_a64_name
    mov x4, #300
.Lstk_a64_name:
    cbz x4, .Lstk_a64_name_done
    ldrb w9, [x3]
    add x3, x3, #1
    strb w9, [x25]
    add x25, x25, #1
    sub x4, x4, #1
    b .Lstk_a64_name
.Lstk_a64_name_done:
    mov w0, #5
    bl .Lpanic_a64_text
    ldr x0, [sp, #112]
    bl .Lstk_a64_string
    cmp x1, #500
    b.ls .Lstk_a64_file
    add x0, x0, x1
    sub x0, x0, #500
    mov x1, #500
.Lstk_a64_file:
    cbz x1, .Lstk_a64_file_done
    ldrb w9, [x0]
    add x0, x0, #1
    strb w9, [x25]
    add x25, x25, #1
    sub x1, x1, #1
    b .Lstk_a64_file
.Lstk_a64_file_done:
    ldr x0, [sp, #104]
    mov x23, #1
    bl .Lpanic_a64_colon_dec
    mov w9, #41
    strb w9, [x25]
    mov w9, #10
    strb w9, [x25, #1]
    add x25, x25, #2
.Lstk_a64_write:
    add x1, sp, #176
    sub x2, x25, x1
    mov x0, #2
    mov x8, #64
    svc #0
.Lstk_a64_emit_done:
    ldr x30, [sp, #128]
    ret
