// SPDX-License-Identifier: MPL-2.0
//! x86-64 code for `CopyMem` (constant size) and `MemCopy` (element count).

thread_local! {
    static SITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn sites_get() -> usize {
    SITES.with(|c| c.get())
}

pub(crate) fn sites_set(n: usize) {
    SITES.with(|c| c.set(n));
}

/// The labels of one copy, each followed by its number; `parcodegen.rs` renumbers them.
pub(crate) const LABELS: [&str; 6] =
    [".Lmcpy_small", ".Lmcpy_big", ".Lmcpy_done", ".Lmcpy_dist", ".Lmcpy_block", ".Lmcpy_elem"];

/// Emit the copy. `rdi` = dst, `rsi` = src, `rcx` = element count; `rax` is
/// scratch (never the home of a value). `rep movs` has a start-up cost of a
/// few dozen cycles, so a short copy (under 64 bytes) runs a plain loop with
/// the same forward, element by element order instead.
pub(crate) const SMALL_COPY_MAX: u64 = 64;

pub(crate) fn emit_copy_mem(e: &mut crate::codegen_x86::Emitter, size: u64) {
    if size == 0 {
        return;
    }
    if size > SMALL_COPY_MAX {
        e.line(&format!("mov rcx, {}", size));
        e.line("cld");
        e.line("rep movsb");
        return;
    }
    // The kernel profile has no SSE unit switched on (SPEC 2: floating point only on request).
    let sse = !crate::prof::is_kernel();
    let mut off: u64 = 0;
    while off < size {
        let left = size - off;
        let (load, store) = if left >= 16 && sse {
            (format!("movdqu xmm0, xmmword ptr [rsi+{}]", off), format!("movdqu xmmword ptr [rdi+{}], xmm0", off))
        } else if left >= 8 {
            (format!("mov rax, qword ptr [rsi+{}]", off), format!("mov qword ptr [rdi+{}], rax", off))
        } else if left >= 4 {
            (format!("mov eax, dword ptr [rsi+{}]", off), format!("mov dword ptr [rdi+{}], eax", off))
        } else if left >= 2 {
            (format!("mov ax, word ptr [rsi+{}]", off), format!("mov word ptr [rdi+{}], ax", off))
        } else {
            (format!("mov al, byte ptr [rsi+{}]", off), format!("mov byte ptr [rdi+{}], al", off))
        };
        e.line(&load);
        e.line(&store);
        off += if left >= 16 && sse { 16 } else if left >= 8 { 8 } else if left >= 4 { 4 } else if left >= 2 { 2 } else { 1 };
    }
}

pub(crate) fn emit_rep(e: &mut crate::codegen_x86::Emitter, esz: u8) {
    let id = SITES.with(|c| c.replace(c.get() + 1));
    let [small, big, done, dist, block, elem] = LABELS.map(|label| format!("{label}{id}"));
    let (mov_reg, instr, step) = match esz {
        1 => ("al", "movsb", 1),
        4 => ("eax", "movsd", 4),
        _ => ("rax", "movsq", 8),
    };
    // The kernel profile has no SSE unit switched on.
    if !crate::prof::is_kernel() {
        emit_disjoint_blocks(e, step, [&dist, &block, &elem, &done]);
    }
    e.line(&format!("cmp rcx, {}", 64 / step));
    e.line(&format!("jae {}", big));
    e.line("test rcx, rcx");
    e.line(&format!("jz {}", done));
    e.raw(&format!("{}:", small));
    let w = match esz {
        1 => "byte",
        4 => "dword",
        _ => "qword",
    };
    e.line(&format!("mov {}, {} ptr [rsi]", mov_reg, w));
    e.line(&format!("mov {} ptr [rdi], {}", w, mov_reg));
    e.line(&format!("add rsi, {}", step));
    e.line(&format!("add rdi, {}", step));
    e.line("dec rcx");
    e.line(&format!("jnz {}", small));
    e.line(&format!("jmp {}", done));
    e.raw(&format!("{}:", big));
    e.line("cld");
    e.line(&format!("rep {}", instr));
    e.raw(&format!("{}:", done));
}

/// Copies of 16 to this many bytes use 16 byte blocks; longer ones are left to `rep movs`.
const BLOCK_COPY_MAX: u64 = 256;

/// Moving whole blocks reorders loads and stores, which equals the element by element copy only if the
/// ranges do not overlap: that is tested at run time. Falls through when it does not apply.
fn emit_disjoint_blocks(e: &mut crate::codegen_x86::Emitter, step: u64, labels: [&str; 4]) {
    let [positive, block, skip, done] = labels;
    e.line(&format!("cmp rcx, {}", 16 / step));
    e.line(&format!("jb {}", skip));
    e.line(&format!("cmp rcx, {}", BLOCK_COPY_MAX / step));
    e.line(&format!("ja {}", skip));
    e.line("mov rax, rdi");
    e.line("sub rax, rsi");
    e.line(&format!("jns {}", positive));
    e.line("neg rax");
    e.raw(&format!("{}:", positive));
    if step > 1 {
        e.line(&format!("shr rax, {}", step.trailing_zeros()));
    }
    e.line("cmp rax, rcx");
    e.line(&format!("jb {}", skip));
    if step > 1 {
        e.line(&format!("shl rcx, {}", step.trailing_zeros()));
    }
    // rcx = offset of the last block, which may overlap the one before it.
    e.line("sub rcx, 16");
    e.line("xor eax, eax");
    e.raw(&format!("{}:", block));
    e.line("movdqu xmm0, xmmword ptr [rsi+rax]");
    e.line("movdqu xmmword ptr [rdi+rax], xmm0");
    e.line("add rax, 16");
    e.line("cmp rax, rcx");
    e.line(&format!("jb {}", block));
    e.line("movdqu xmm0, xmmword ptr [rsi+rcx]");
    e.line("movdqu xmmword ptr [rdi+rcx], xmm0");
    e.line(&format!("jmp {}", done));
    e.raw(&format!("{}:", skip));
}
