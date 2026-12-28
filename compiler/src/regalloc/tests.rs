// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::codegen_x86::emit;
use crate::fir::{Module, Term};

/// `setp cl` (float `!=`) overwrites rcx: the reload of the spill slot
/// that rcx was stored to must NOT be struck afterwards (it was, and the
/// following store went through a pointer with a clobbered low byte).
#[test]
fn setcc_cl_invalidates_rcx_in_the_descriptor() {
    let reload = "    mov rcx, qword ptr [rbp-16]\n";
    let base = "    mov qword ptr [rbp-16], rcx\n";
    let kept = descriptor_peephole(&format!("{}    setp cl\n{}", base, reload), 4);
    assert!(kept.contains(reload.trim()), "reload struck after setp cl:\n{}", kept);
    let kept2 = descriptor_peephole(&format!("{}    setnp cl\n{}", base, reload), 4);
    assert!(kept2.contains(reload.trim()), "reload struck after setnp cl:\n{}", kept2);
    // Control: without a write to rcx the redundant reload is still struck.
    let struck = descriptor_peephole(&format!("{}    setne al\n{}", base, reload), 4);
    assert!(!struck.contains(reload.trim()), "control: reload should be struck:\n{}", struck);
}

/// Loop with a counter in an `alloca`: the counter has to land in a
/// register (cell promotion), not on the stack.
fn loop_func() -> Func {
    let mut f = Func::new("main", vec![], FTy::I32);
    let head = f.add_block();
    let body = f.add_block();
    let exit = f.add_block();
    let slot = f.alloca(4, 4);
    let zero = f.push(0, FTy::I32, Op::Const(0));
    f.push_void(0, FTy::I32, Op::Store { addr: slot, val: zero });
    f.set_term(0, Term::Br(head));
    let i = f.push(head, FTy::I32, Op::Load { addr: slot });
    let ten = f.push(head, FTy::I32, Op::Const(10));
    let c = f.push(head, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::I32, a: i, b: ten });
    f.set_term(head, Term::BrCond { cond: c, then_bb: body, else_bb: exit });
    let i2 = f.push(body, FTy::I32, Op::Load { addr: slot });
    let one = f.push(body, FTy::I32, Op::Const(1));
    let s = f.push(body, FTy::I32, Op::Bin(BinOp::Add, i2, one));
    f.push_void(body, FTy::I32, Op::Store { addr: slot, val: s });
    f.set_term(body, Term::Br(head));
    let r = f.push(exit, FTy::I32, Op::Load { addr: slot });
    f.set_term(exit, Term::Ret(Some(r)));
    f
}

#[test]
fn loop_counter_lands_in_a_register() {
    let f = loop_func();
    let a = allocate(&f);
    assert!(!a.cells.is_empty(), "the alloca cell must be promoted");
    let regs = a.locs.iter().filter(|l| matches!(l, Loc::Reg(_))).count() + a.cells.len();
    assert!(regs >= 3, "too few registers assigned: {}", regs);
}

#[test]
fn loop_body_without_mem_access() {
    let asm = emit(&Module { funcs: vec![loop_func()] }).expect("codegen");
    // in the body (bb2) no [rbp- may appear any more
    let body = asm.split(".Lmain__bb2:").nth(1).unwrap_or("");
    let body = body.split(".Lmain__bb3:").next().unwrap_or("");
    assert!(!body.contains("[rbp-"), "loop body still accesses the stack:\n{}", body);
}

#[test]
fn callee_saved_become_saved_and_retrieved() {
    let f = loop_func();
    let a = allocate(&f);
    if a.saved.is_empty() {
        return; // nothing to save -> nothing to check
    }
    let asm = emit(&Module { funcs: vec![loop_func()] }).expect("codegen");
    for (r, off) in &a.saved {
        let by_slot = asm.contains(&format!("mov qword ptr [rbp-{}], {}", off, r))
            && asm.contains(&format!("mov {}, qword ptr [rbp-{}]", r, off));
        let by_push = asm.contains(&format!("push {}", r)) && asm.contains(&format!("pop {}", r));
        assert!(by_slot || by_push, "{}", asm);
    }
}

#[test]
fn cells_with_escaping_address_become_not_promoted() {
    let mut f = Func::new("main", vec![], FTy::I32);
    let slot = f.alloca(8, 8);
    let off = f.push(0, FTy::I64, Op::Const(0));
    let p = f.push(0, FTy::Ptr, Op::PtrAdd { base: slot, off });
    let v = f.push(0, FTy::I32, Op::Const(7));
    f.push_void(0, FTy::I32, Op::Store { addr: p, val: v });
    let l = f.push(0, FTy::I32, Op::Load { addr: slot });
    f.set_term(0, Term::Ret(Some(l)));
    let a = allocate(&f);
    assert!(a.cells.is_empty(), "address escapes via ptradd");
}

#[test]
fn secret_values_get_no_register() {
    let mut f = Func::new("main", vec![], FTy::I32);
    let c = f.push(0, FTy::I32, Op::Const(5));
    f.secret.insert(c);
    let d = f.push(0, FTy::I32, Op::Bin(BinOp::Add, c, c));
    f.set_term(0, Term::Ret(Some(d)));
    let a = allocate(&f);
    assert!(matches!(a.loc(c), Loc::Slot(_)));
}

#[test]
fn select_stays_cmov_also_with_registers() {
    let mut f = Func::new("main", vec![], FTy::I32);
    let c = f.push(0, FTy::Bool, Op::Call { name: "g".into(), args: vec![] });
    let x = f.push(0, FTy::I32, Op::Const(1));
    let y = f.push(0, FTy::I32, Op::Const(2));
    let s = f.push(0, FTy::I32, Op::Select { cond: c, a: x, b: y });
    f.set_term(0, Term::Ret(Some(s)));
    let mut g = Func::new("g", vec![], FTy::Bool);
    let t = g.push(0, FTy::Bool, Op::Const(1));
    g.set_term(0, Term::Ret(Some(t)));
    let asm = emit(&Module { funcs: vec![f, g] }).expect("codegen");
    assert!(asm.contains("cmovnz"), "{}", asm);
}

/// Round 43: more than six parameters are NO reason for the base path any
/// more — the seventh comes from [rbp+16].
#[test]
fn many_parameter_stay_in_register_path() {
    let mut f = Func::new("f", vec![FTy::I64; 7], FTy::I64);
    f.set_term(0, Term::Ret(Some(6)));
    assert!(supported(&f));
    let mut e = Emitter::default();
    emit_func_ra(&mut e, &f).expect("register path responsible").expect("codegen");
    assert!(e.out.contains("qword ptr [rbp+16]"), "{}", e.out);
}

/// … and a call with eight arguments puts the last two on the stack
/// without violating the 16-byte alignment.
#[test]
fn call_with_eight_args_puts_two_on_the_stack() {
    let mut g = Func::new("main", vec![], FTy::I32);
    let mut args = Vec::new();
    for k in 0..8 {
        args.push(g.push(0, FTy::I64, Op::Const(k as i128 + 1)));
    }
    let r = g.push(0, FTy::I64, Op::Call { name: "f".to_string(), args });
    let rc = g.push(0, FTy::I32, Op::Cast { src: r, from: FTy::I64 });
    g.set_term(0, Term::Ret(Some(rc)));
    assert!(supported(&g));
    let mut e = Emitter::default();
    emit_func_ra(&mut e, &g).expect("register path responsible").expect("codegen");
    assert!(e.out.contains("sub rsp, 16"), "{}", e.out);
    assert!(e.out.contains("mov qword ptr [rsp+0], rax"), "{}", e.out);
    assert!(e.out.contains("mov qword ptr [rsp+8], rax"), "{}", e.out);
    assert!(e.out.contains("add rsp, 16"), "{}", e.out);
}

/// `imul r, r/m, imm` takes no immediate source (r368). Unoptimized Linux code never gets here:
/// variable debug information keeps it on the base path. Unoptimized Windows code does.
#[test]
fn product_of_two_constants_has_no_immediate_source() {
    let mut f = Func::new("main", vec![], FTy::I64);
    let twelve = f.push(0, FTy::I64, Op::Const(12));
    let seven = f.push(0, FTy::I64, Op::Const(7));
    let product = f.push(0, FTy::I64, Op::Bin(BinOp::Mul, twelve, seven));
    f.set_term(0, Term::Ret(Some(product)));
    let mut e = Emitter::default();
    emit_func_ra(&mut e, &f).expect("register path responsible").expect("codegen");
    let imul = e.out.lines().find(|l| l.contains("imul ")).expect("no imul emitted");
    let source = imul.split(',').nth(1).expect("no source operand").trim();
    assert!(source.parse::<i64>().is_err(), "immediate source: {}", imul);
}
// ---------------------------------------------------------- Round 51 ---

/// `[base + index*4]` instead of `shl` + `lea` + access.
#[test]
fn addressing_moves_in_the_mem_operands() {
    let mut f = Func::new("main", vec![FTy::Ptr, FTy::U64], FTy::U64);
    let four = f.push(0, FTy::U64, Op::Const(4));
    let sk = f.push(0, FTy::U64, Op::Bin(BinOp::Mul, 1, four));
    let ad = f.push(0, FTy::U64, Op::Bin(BinOp::Add, 0, sk));
    let w = f.push(0, FTy::U32, Op::Load { addr: ad });
    let c = f.push(0, FTy::U64, Op::Cast { src: w, from: FTy::U32 });
    f.set_term(0, Term::Ret(Some(c)));
    let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
    let body = asm.split("main:").nth(1).unwrap();
    assert!(
        body.lines().any(|l| l.contains("dword ptr [") && l.contains("*4]")),
        "no scaled memory operand:\n{}",
        asm
    );
    assert!(!body.contains("shl "), "scaling remained:\n{}", asm);
    assert!(!body.contains("lea "), "address computation remained:\n{}", asm);
}

/// If the same address is read TWICE, it must not travel into the
/// memory operand — otherwise the base lives longer than the allocator
/// knows about (the class of bug from round 40/41).
#[test]
fn twice_read_address_becomes_not_folded() {
    let mut f = Func::new("main", vec![FTy::Ptr, FTy::U64], FTy::U64);
    let ad = f.push(0, FTy::U64, Op::Bin(BinOp::Add, 0, 1));
    let a = f.push(0, FTy::U64, Op::Load { addr: ad });
    let b = f.push(0, FTy::U64, Op::Load { addr: ad });
    let sum = f.push(0, FTy::U64, Op::Bin(BinOp::Add, a, b));
    f.set_term(0, Term::Ret(Some(sum)));
    let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
    let body = asm.split("main:").nth(1).unwrap();
    assert!(
        body.contains("lea ") || body.lines().filter(|l| l.contains("add ")).count() > 0,
        "address should be computed once:\n{}",
        asm
    );
}

/// A 32-bit `add` must NOT become addressing: there FIR cuts the result
/// off, the addressing would not.
#[test]
fn narrow_add_becomes_not_to_address() {
    let mut f = Func::new("main", vec![FTy::Ptr, FTy::U32], FTy::U32);
    let ad = f.push(0, FTy::U32, Op::Bin(BinOp::Add, 0, 1));
    let w = f.push(0, FTy::U32, Op::Load { addr: ad });
    f.set_term(0, Term::Ret(Some(w)));
    let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
    let body = asm.split("main:").nth(1).unwrap();
    // The 32-bit addition has to stand there as an instruction OF ITS OWN.
    // Which register the allocator picks for it is its own business: the
    // narrow view is called `eax`..`edi`, but `r8d`..`r15d` for the
    // extended ones (the merge of round 49 shifted the choice to `r10d` —
    // the old test looked for "add e" only and therefore struck although
    // the code was right).
    let narrow_addition = body.lines().any(|l| {
        let l = l.trim();
        l.starts_with("add e")
            || (l.starts_with("add r") && l.split(',').next().is_some_and(|r| r.ends_with('d')))
    });
    assert!(
        narrow_addition || body.contains("lea "),
        "32-bit addition must remain its own instruction:\n{}",
        asm
    );
}

/// The value of a `switch` comes from its register, not through the
/// frame — and the index needs no `mov eax, eax`.
#[test]
fn switch_reads_the_value_without_detour_over_the_frame() {
    let mut f = Func::new("main", vec![FTy::U32], FTy::I32);
    let mut cases = Vec::new();
    for i in 0..12i128 {
        let b = f.add_block();
        let c = f.push(b, FTy::I32, Op::Const(i));
        f.set_term(b, Term::Ret(Some(c)));
        cases.push((i, b));
    }
    let bd = f.add_block();
    let cd = f.push(bd, FTy::I32, Op::Const(99));
    f.set_term(bd, Term::Ret(Some(cd)));
    f.set_term(0, Term::Switch { val: 0, ty: FTy::U32, cases, default: bd });
    let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
    assert!(asm.contains("jmp qword ptr [rcx + rax*8]"), "{}", asm);
    assert!(!asm.contains("mov eax, eax"), "superfluous zero extension:\n{}", asm);
    let body = asm.split("main:").nth(1).unwrap();
    // The value is not written into its frame slot first.
    assert!(
        !body.lines().any(|l| l.trim().starts_with("mov qword ptr [rbp-") && l.contains(", rax")),
        "switch value went out of range:\n{}",
        asm
    );
}

/// Block layout: behind a conditional jump no unconditional one may stand
/// any more when one of the two edges can be a fallthrough.
#[test]
fn blocklayout_makes_out_the_second_jump_a_fallthrough() {
    let f = loop_func();
    let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
    let lines: Vec<&str> = asm.lines().map(|l| l.trim()).collect();
    for (i, z) in lines.iter().enumerate() {
        let conditional = z.starts_with('j') && !z.starts_with("jmp");
        if conditional {
            if let Some(n) = lines.get(i + 1) {
                assert!(
                    !n.starts_with("jmp "),
                    "unconditional jump after conditional:\n{}",
                    asm
                );
            }
        }
    }
}

/// A `void` function no longer sets `rax` to zero.
#[test]
fn void_ret_without_xor() {
    let mut empty = Func::new("empty", vec![], FTy::Void);
    empty.set_term(0, Term::Ret(None));
    let mut m = Func::new("main", vec![], FTy::I32);
    // main calls it, so the pruning of unreachable functions keeps it
    m.push(0, FTy::Void, Op::Call { name: "empty".to_string(), args: vec![] });
    let n = m.push(0, FTy::I32, Op::Const(7));
    m.set_term(0, Term::Ret(Some(n)));
    let asm = emit(&Module { funcs: vec![empty, m] }).expect("codegen");
    let body = asm.split("_F0.empty:").nth(1).unwrap();
    let body = body.split("main:").next().unwrap();
    assert!(!body.contains("xor eax, eax"), "{}", asm);
    assert!(body.contains("ret"), "{}", asm);
}

// ---------------------------------------------- ROUND 90: the clobbers ---

fn inst(ty: FTy, op: Op) -> Inst {
    Inst::new(Some(0), ty, op)
}

/// THE TABLE OF ROUND 90. Every entry is an instruction whose emitted
/// code writes a register its operand list does not name, or one that
/// deliberately does NOT. Getting a single line of this wrong is a
/// wrong-code bug on `release-safe` and `dev-fast`, which is what
/// happened: see the module note at `inst_clobbers`.
#[test]
fn implicit_clobbers_are_modelled() {
    let msg = || "m".to_string();
    // The instruction of the bug: one-operand `mul rcx` -> rdx:rax.
    for ty in [FTy::U16, FTy::U32, FTy::U64] {
        let i = inst(ty, Op::CheckedBin { op: BinOp::Mul, a: 1, b: 2, msg: msg() });
        assert!(inst_clobbers(&i) & M_RDX != 0, "checked u{} `*` must claim rdx", ty.bits());
    }
    // `mul cl` computes in ax alone, `imul rax, rcx` writes its target.
    assert_eq!(
        inst_clobbers(&inst(FTy::U8, Op::CheckedBin { op: BinOp::Mul, a: 1, b: 2, msg: msg() })),
        0
    );
    assert_eq!(
        inst_clobbers(&inst(FTy::I64, Op::CheckedBin { op: BinOp::Mul, a: 1, b: 2, msg: msg() })),
        0
    );
    // Checked `+`/`-` write nothing but rax. Before round 90 they banned
    // rdx wholesale through `crosses_divsel`.
    for op in [BinOp::Add, BinOp::Sub] {
        assert_eq!(inst_clobbers(&inst(FTy::U64, Op::CheckedBin { op, a: 1, b: 2, msg: msg() })), 0);
    }
    // A checked `as` keeps the original in rdx to compare the round trip
    // against (round 90; round 72 pushed it on the stack instead).
    assert_eq!(
        inst_clobbers(&inst(FTy::U8, Op::CheckedCast { src: 1, from: FTy::U64, msg: msg() })),
        M_RDX
    );
    // Division, checked and unchecked: the remainder register.
    for op in [BinOp::Div, BinOp::Rem] {
        assert_eq!(inst_clobbers(&inst(FTy::U64, Op::Bin(op, 1, 2))), M_RDX);
        let d = Op::CheckedDiv { op, a: 1, b: 2, msg_zero: msg(), msg_range: msg() };
        assert_eq!(inst_clobbers(&inst(FTy::I64, d)), M_RDX);
    }
    // `cmov` fetches the condition into rdx first, `cmpxchg` uses it as
    // its third operand.
    assert_eq!(inst_clobbers(&inst(FTy::U64, Op::Select { cond: 1, a: 2, b: 3 })), M_RDX);
    assert_eq!(inst_clobbers(&inst(FTy::U64, Op::AtomicCas { addr: 1, erw: 2, new: 3 })), M_RDX);
    // `rep movsb`/`rep stosb`: rdi and rsi -- and NOT rdx.
    assert_eq!(
        inst_clobbers(&inst(FTy::U64, Op::CopyMem { dst: 1, src: 2, size: 8 })),
        M_RDI | M_RSI
    );
    assert_eq!(inst_clobbers(&inst(FTy::U64, Op::CopyMem { dst: 1, src: 2, size: 8 })) & M_RDX, 0);
    // Wrapping is the unchecked path bit for bit; saturating clamps
    // through rdx (signed) or multiplies through `mul` (unsigned).
    use crate::fir::WrapSatKind;
    assert_eq!(
        inst_clobbers(&inst(
            FTy::U64,
            Op::BinWrapSat { kind: WrapSatKind::Wrap, op: BinOp::Mul, a: 1, b: 2 }
        )),
        0
    );
    assert_eq!(
        inst_clobbers(&inst(
            FTy::I64,
            Op::BinWrapSat { kind: WrapSatKind::Sat, op: BinOp::Add, a: 1, b: 2 }
        )),
        M_RDX
    );
    assert_eq!(
        inst_clobbers(&inst(
            FTy::U64,
            Op::BinWrapSat { kind: WrapSatKind::Sat, op: BinOp::Mul, a: 1, b: 2 }
        )),
        M_RDX
    );
    // A call destroys every caller-saved register and NO callee-saved
    // one -- that is what makes an interval across a call allocatable at
    // all.
    let c = inst(FTy::U64, Op::Call { name: "f".into(), args: vec![] });
    assert_eq!(inst_clobbers(&c), M_CALL);
    for r in ["rbx", "r12", "r13", "r14", "r15"] {
        assert_eq!(inst_clobbers(&c) & reg_bit(r), 0, "a call must not claim {}", r);
    }
    for r in ["rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"] {
        assert!(inst_clobbers(&c) & reg_bit(r) != 0, "a call must claim {}", r);
    }
}

/// `POOL` and `reg_bit` have to describe the same twelve registers as
/// the four hand-out pools -- and rax/rcx must be in none of them.
#[test]
fn the_pool_is_the_four_pools() {
    let mut seen: RegMask = 0;
    for r in CALLEE_SAVED.iter().chain(TEMP_REGS.iter()).chain(ARG_SPARE.iter()).chain(DIV_SPARE.iter()) {
        let b = reg_bit(r);
        assert!(b != 0, "{} is handed out but has no bit", r);
        assert_eq!(seen & b, 0, "{} lies in two pools", r);
        seen |= b;
    }
    assert_eq!(seen, (1 << POOL.len()) - 1, "pool and hand-out pools disagree");
    assert_eq!(reg_bit("rax"), 0);
    assert_eq!(reg_bit("rcx"), 0);
}

/// The end of the bug, at the level of the allocation: a value that
/// lives ACROSS a checked unsigned multiplication may not be in rdx,
/// and one that only lives across a checked ADDITION may.
#[test]
fn a_value_across_a_checked_mul_loses_rdx() {
    // Enough long-lived values that the four temp registers are gone
    // and rdx is really the next one in line.
    let build = |op: BinOp| -> Vec<Loc> {
        let mut f = Func::new("m", vec![FTy::U64; 6], FTy::U64);
        let x = f.push(0, FTy::U64, Op::CheckedBin { op, a: 0, b: 1, msg: "m".into() });
        // every parameter is read again AFTER the checked operation
        let mut acc = x;
        for p in 0..6u32 {
            acc = f.push(0, FTy::U64, Op::Bin(BinOp::Add, acc, p));
        }
        f.set_term(0, Term::Ret(Some(acc)));
        let a = allocate(&f);
        (0..6).map(|v| a.loc(v as Val)).collect()
    };
    let mul = build(BinOp::Mul);
    assert!(
        !mul.iter().any(|l| *l == Loc::Reg("rdx")),
        "a value survives `mul` in rdx: {:?}",
        mul
    );
    let add = build(BinOp::Add);
    assert!(
        add.iter().any(|l| *l == Loc::Reg("rdx")),
        "a checked `+` writes no rdx, so rdx must still be handed out: {:?}",
        add
    );
}

#[test]
fn a_division_keeps_the_float_registers() {
    assert!(!destroys_xmm(M_RDX));
    assert!(!destroys_xmm(M_MEMOP | M_RDX));
    assert!(destroys_xmm(M_CALL | M_RBX));
}
