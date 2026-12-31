// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::fir::FTy;

/// A function that calls `callee`, or reaches into the collector when there is none.
fn link(name: &str, callee: Option<&str>) -> Func {
    let mut f = Func::new(name, Vec::new(), FTy::Void);
    match callee {
        Some(c) => f.push_void(0, FTy::Void, Op::Call { name: c.to_string(), args: Vec::new() }),
        None => {
            f.push(0, FTy::Ptr, Op::GcAddr { regs: false });
        }
    }
    f.set_term(0, Term::Ret(None));
    f
}

#[test]
fn every_function_on_a_way_into_the_collector_is_found() {
    let mut m = Module::default();
    // callers before callees, the order that needs the longest way back
    for i in 0..300 {
        m.funcs.push(link(&format!("f{i}"), Some(&format!("f{}", i + 1))));
    }
    m.funcs.push(link("f300", None));
    m.funcs.push(link("apart", Some("outside")));
    let reaches = reaching_collector(&m, &name_index(&m));
    assert!(reaches[..=300].iter().all(|&r| r));
    assert!(!reaches[301]);
}
