// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::fir::{FTy, Term};

fn function(name: &str, op: Option<Op>) -> Func {
    let mut f = Func::new(name, Vec::new(), FTy::Void);
    if let Some(op) = op {
        f.push_void(0, FTy::Void, op);
    }
    f.set_term(0, Term::Ret(None));
    f
}

fn assembler(template: String) -> Op {
    let none = Vec::new;
    Op::Asm { template, out: None, in_regs: none(), ins: Vec::new(), out_regs: none(), outs: Vec::new(), clobber: none() }
}

#[test]
fn calls_and_symbols_of_templates_keep_functions_alive() {
    let template = format!("call {}", crate::codegen_x86::label("by_symbol"));
    let call = Op::Call { name: "by_call".to_string(), args: Vec::new() };
    let mut m = Module::default();
    m.funcs.push(function("main", Some(call)));
    m.funcs.push(function("by_call", Some(assembler(template))));
    m.funcs.push(function("by_symbol", None));
    m.funcs.push(function("unused", None));
    assert_eq!(reachable(&m, &[], &[]), [true, true, true, false]);
}
