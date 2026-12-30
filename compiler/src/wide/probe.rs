// SPDX-License-Identifier: MPL-2.0
//! The question "does this machine have AVX2", asked once at the start of the program.

/// One byte: 1 when wide loops may run. Zero until the probe ran, so code that runs without it
/// takes the SSE2 loop.
pub(crate) const AVX2_CELL: &str = "__firn_avx2";
pub(crate) const PROBE: &str = "__firn_probe_avx2";

/// Leaf 1, `ecx`: OSXSAVE (27) and AVX (28).
const OSXSAVE_AND_AVX: u32 = 1 << 27 | 1 << 28;
/// `xcr0`: the system saves the `xmm` (1) and the `ymm` (2) halves on a task switch. The bit of the
/// processor alone is not enough: under a system without it the first `ymm` instruction faults.
const XMM_AND_YMM_STATE: u32 = 1 << 1 | 1 << 2;

pub(crate) fn runtime_asm() -> String {
    // The emitter may still stand in a data section (tables of closures, interfaces or statics).
    format!(
        ".text
{PROBE}:
    push rbx
    xor eax, eax
    xor ecx, ecx
    cpuid
    cmp eax, 7
    jb .Lavx2_done
    mov eax, 1
    xor ecx, ecx
    cpuid
    and ecx, {OSXSAVE_AND_AVX}
    cmp ecx, {OSXSAVE_AND_AVX}
    jne .Lavx2_done
    xor ecx, ecx
    xgetbv
    and eax, {XMM_AND_YMM_STATE}
    cmp eax, {XMM_AND_YMM_STATE}
    jne .Lavx2_done
    mov eax, 7
    xor ecx, ecx
    cpuid
    shr ebx, 5
    and ebx, 1
    mov byte ptr [rip + {AVX2_CELL}], bl
.Lavx2_done:
    pop rbx
    ret
{bss}
{AVX2_CELL}:
    .zero 1
.text",
        bss = crate::target::bss()
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_probe_is_code_wherever_the_emitter_stands() {
        assert!(super::runtime_asm().starts_with(".text\n"));
    }

    #[test]
    fn the_probe_of_a_windows_build_has_no_elf_section_syntax() {
        crate::target::flag_set("x86_64-windows").unwrap();
        let asm = super::runtime_asm();
        crate::target::reset();
        assert!(asm.contains(".section .bss,\"bw\""), "{asm}");
        assert!(!asm.contains("@nobits"), "{asm}");
    }
}
