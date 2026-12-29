// SPDX-License-Identifier: MPL-2.0
//! Inline assembler on the register path: which registers a template destroys, which templates
//! need the base path, and the emission of the block.
//!
//! The operand registers are the caller-saved ones only (`core.rs` refuses the rest), so a
//! template destroys at most what a call destroys. Many sources name no `clobber` for a register
//! they write, because on the base path that never mattered; the template text decides, not the
//! declaration.

use super::*;

/// The text passes behind the emission (`peephole.rs`, `superopt`, `phisink`, ...) must neither
/// read nor change a hand written line. They see this one unknown instruction instead, which each
/// of them treats as "may touch anything"; `expand_asm_blocks` puts the template back at the end.
const PLACEHOLDER: &str = "asmblock_";

/// Instructions that write no pool register besides the ones written down.
const EXPLICIT: [&str; 61] = [
    "mov", "movabs", "movzx", "movsx", "movsxd", "lea", "add", "sub", "adc", "sbb", "and", "or", "xor", "cmp",
    "test", "not", "neg", "inc", "dec", "shl", "shr", "sar", "rol", "ror", "bt", "bts", "btr", "bsf", "bsr",
    "popcnt", "tzcnt", "lzcnt", "bswap", "xchg", "xadd", "cmpxchg", "push", "pop", "pushfq", "popfq", "cli",
    "sti", "hlt", "pause", "nop", "cld", "lfence", "mfence", "sfence", "wbinvd", "invlpg", "clflush", "clflushopt",
    "clwb", "stac", "clac", "in", "out", "rdrand", "rdseed", "wrmsr",
];

/// Instructions that write `rdx` without naming it.
const WRITES_RDX: [&str; 9] = ["rdtsc", "rdtscp", "rdmsr", "rdpmc", "xgetbv", "mul", "div", "idiv", "cqo"];

const STRING_OPS: [&str; 9] =
    ["movsb", "movsw", "movsq", "stosb", "stosw", "stosd", "stosq", "lodsb", "lodsq"];

const PREFIXES: [&str; 5] = ["lock", "rep", "repe", "repne", "repz"];

/// Instructions that leave the block or work on the frame of the function.
const LEAVES_OR_FRAMES: [&str; 12] = [
    "call", "ret", "iretq", "iret", "sysretq", "sysret", "sysexit", "swapgs", "leave", "enter", "int", "vmrun",
];

/// The instructions of a template: one per line or `;`, without comments, labels and prefixes.
fn statements(template: &str) -> impl Iterator<Item = &str> {
    template.split(['\n', ';']).map(|s| s.split('#').next().unwrap_or("").trim()).map(strip_labels).map(strip_prefixes).filter(|s| !s.is_empty())
}

fn strip_labels(mut s: &str) -> &str {
    while let Some((head, rest)) = s.split_once(':') {
        if head.is_empty() || !head.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
            break;
        }
        s = rest.trim_start();
    }
    s
}

fn strip_prefixes(mut s: &str) -> &str {
    while let Some((head, rest)) = s.split_once(char::is_whitespace) {
        if !PREFIXES.contains(&head) {
            break;
        }
        s = rest.trim_start();
    }
    s
}

fn split_mnemonic(s: &str) -> (&str, &str) {
    s.split_once(char::is_whitespace).map_or((s, ""), |(m, r)| (m, r.trim()))
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
}

/// The 64-bit name of a general purpose register at any width.
fn trunk(word: &str) -> Option<&'static str> {
    const ALL: [&str; 15] = [
        "rax", "rcx", "rdx", "rbx", "rsi", "rdi", "rbp", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15",
    ];
    match word {
        "ah" => return Some("rax"),
        "ch" => return Some("rcx"),
        "dh" => return Some("rdx"),
        "bh" => return Some("rbx"),
        "rsp" | "esp" | "sp" | "spl" => return Some("rsp"),
        _ => {}
    }
    ALL.into_iter().find(|r| [8, 16, 32, 64].iter().any(|&bits| rn(r, bits) == word))
}

fn mentioned(s: &str) -> RegMask {
    words(s).filter_map(trunk).fold(0, |m, r| m | reg_bit(r))
}

/// Pool registers a block destroys: operands, declared clobbers and what the template writes.
/// An instruction this file does not know counts as a call.
pub(super) fn asm_clobbers(op: &Op) -> RegMask {
    let Op::Asm { template, out, in_regs, out_regs, clobber, .. } = op else { return 0 };
    let named = in_regs.iter().chain(out_regs).chain(clobber).chain(out);
    let operands = named.fold(0, |m, r| m | mentioned(r));
    statements(template).fold(operands, |mask, s| {
        let (mnemonic, _) = split_mnemonic(s);
        mask | mentioned(s) | implicit_writes(mnemonic)
    })
}

fn implicit_writes(mnemonic: &str) -> RegMask {
    if EXPLICIT.contains(&mnemonic) || mnemonic.starts_with('j') || mnemonic.starts_with("set") || mnemonic.starts_with("cmov") {
        0
    } else if WRITES_RDX.contains(&mnemonic) {
        M_RDX
    } else if STRING_OPS.contains(&mnemonic) {
        M_MEMOP
    } else {
        M_CALL
    }
}

/// Does the template rely on the frame or the registers of the base path? That is so when it
/// leaves the block, works on `rsp`/`rbp`, or touches a callee-saved register: a context switch
/// stores the caller's `rbx`, and only a function that hands out no register still has it.
pub(super) fn asm_needs_base_path(template: &str) -> bool {
    statements(template).any(|s| {
        let (mnemonic, operands) = split_mnemonic(s);
        if LEAVES_OR_FRAMES.contains(&mnemonic) || (mnemonic.starts_with('j') && !is_local_target(operands)) {
            return true;
        }
        let reads_rsp = mnemonic == "mov" && operands.split_once(',').is_some_and(|(d, src)| trunk(d.trim()).is_some_and(|r| r != "rsp") && src.trim() == "rsp");
        words(s).filter_map(trunk).any(|r| r == "rbp" || (r == "rsp" && !reads_rsp) || CALLEE_SAVED.contains(&r))
    })
}

/// `1b` / `1f`: the jump stays inside the block.
fn is_local_target(target: &str) -> bool {
    let digits = target.trim_end_matches(['b', 'f']);
    target.len() == digits.len() + 1 && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

pub(super) fn emit_asm(e: &mut Emitter, ra: &Ra, i: &Inst) -> Result<(), String> {
    let Op::Asm { template, out, in_regs, ins, out_regs, outs, .. } = &i.op else {
        return Err("internal error: emit_asm without an asm block".to_string());
    };
    let trunk_of = |r: &String| crate::core::stem(r).ok_or_else(|| format!("unknown asm register '{}'", r));
    // No input lives in a register of the block (`op_pins`), so no load destroys a later one.
    for (r, v) in in_regs.iter().zip(ins) {
        ra.load_full(e, trunk_of(r)?, *v);
    }
    e.line(&format!("{}{}", PLACEHOLDER, e.asm_blocks.len()));
    e.asm_blocks.push(template.clone());
    let value = match (out, i.dst) {
        (Some(r), Some(d)) => Some((trunk_of(r)?, d)),
        (Some(_), None) => return Err("internal error: asm with out but without target".to_string()),
        (None, _) => None,
    };
    if outs.is_empty() {
        if let Some((r, d)) = value {
            ra.store_dst(e, d, r);
        }
        return Ok(());
    }
    // The pointers may lie in the frame and then need a register, which may itself be an output:
    // all outputs go on the stack first. The value comes last, its home may be that of a pointer.
    if let Some((r, _)) = value {
        e.line(&format!("push {}", r));
    }
    for r in out_regs {
        e.line(&format!("push {}", trunk_of(r)?));
    }
    for pointer in outs.iter().rev() {
        e.line("pop rax");
        ra.load_full(e, "rcx", *pointer);
        e.line("mov qword ptr [rcx], rax");
    }
    if let Some((_, d)) = value {
        e.line("pop rax");
        ra.store_dst(e, d, "rax");
    }
    Ok(())
}

/// Puts the templates back in place of their placeholders. Has to be the last step over the text.
pub(super) fn expand_asm_blocks(text: String, blocks: &[String]) -> String {
    if blocks.is_empty() {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let block = line.trim_start().strip_prefix(PLACEHOLDER).and_then(|n| n.parse::<usize>().ok()).and_then(|n| blocks.get(n));
        match block {
            Some(template) => {
                out.push_str("    # asm (volatile): must be neither removed nor moved\n");
                for l in template.split('\n') {
                    out.push_str("    ");
                    out.push_str(l);
                    out.push('\n');
                }
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asm(template: &str, in_regs: &[&str], out: Option<&str>) -> Op {
        Op::Asm {
            template: template.to_string(),
            out: out.map(str::to_string),
            in_regs: in_regs.iter().map(|r| r.to_string()).collect(),
            ins: (0..in_regs.len() as Val).collect(),
            out_regs: Vec::new(),
            outs: Vec::new(),
            clobber: Vec::new(),
        }
    }

    #[test]
    fn undeclared_writes_are_clobbers() {
        assert_eq!(asm_clobbers(&asm("cli", &[], None)), 0);
        assert_eq!(asm_clobbers(&asm("rdtsc\nshl rdx, 32\nor rax, rdx", &[], Some("rax"))), M_RDX);
        assert_eq!(asm_clobbers(&asm("mov r9d, 1; 1: dec r10b\njnz 1b", &["rdi"], None)), M_R9 | M_R10 | M_RDI);
        assert_eq!(asm_clobbers(&asm("cld\nrep stosq", &["rcx"], None)), M_MEMOP);
        assert_eq!(asm_clobbers(&asm("mul rcx", &[], None)), M_RDX);
    }

    #[test]
    fn an_unknown_instruction_counts_as_a_call() {
        assert_eq!(asm_clobbers(&asm("syscall", &["rax"], None)), M_CALL);
        assert_eq!(asm_clobbers(&asm("movdqu xmm0, [rdi]", &["rdi"], None)), M_CALL);
    }

    #[test]
    fn templates_that_need_the_base_path() {
        for t in ["call rax", "iretq", "mov rsp, rdi", "push rbx\ncpuid\npop rbx", "mov [rdi], r12", "jmp kentry", "lea rax, [rbp+8]", "sub rsp, 8"] {
            assert!(asm_needs_base_path(t), "{}", t);
        }
        for t in ["mov rax, rsp", "pushfq\npop rax\ncli", "1:\ndec rcx\njnz 1b", "mov cr3, rax", "mov rax, qword ptr gs:[224]"] {
            assert!(!asm_needs_base_path(t), "{}", t);
        }
    }

    /// A block between the definition and the use of many values: none of them may live in a
    /// register the block writes, and the hand written lines reach the output untouched.
    #[test]
    fn values_survive_a_block() {
        let mut f = Func::new("f", vec![FTy::U64; 6], FTy::U64);
        let old = f.push(0, FTy::U64, asm("mov rax, r8\nmov r8, 7\nmov eax, eax", &["r8"], Some("rax")));
        let sum = (0..6).fold(old, |s, p| f.push(0, FTy::U64, Op::Bin(BinOp::Add, s, p)));
        f.set_term(0, Term::Ret(Some(sum)));
        assert!(supported(&f));
        let a = allocate(&f);
        for p in 0..6 {
            assert_ne!(a.loc(p), Loc::Reg("r8"), "%{} lives across the block", p);
        }
        let text = emit_variant(&f).expect("codegen");
        assert!(text.contains("    mov rax, r8\n    mov r8, 7\n    mov eax, eax\n"), "{}", text);
        assert!(!text.contains(PLACEHOLDER), "{}", text);
    }
}
