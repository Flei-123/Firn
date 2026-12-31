// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::fir::FTy;

/// `name(p)` hands `p` on to `callee`, or returns it when there is none.
fn link(name: &str, callee: Option<&str>) -> Func {
    let mut f = Func::new(name, vec![FTy::Ptr], FTy::Void);
    let p: Val = 0;
    match callee {
        Some(c) => {
            f.push_void(0, FTy::Void, Op::Call { name: c.to_string(), args: vec![p] });
            f.set_term(0, Term::Ret(None));
        }
        None => f.set_term(0, Term::Ret(Some(p))),
    }
    f
}

#[test]
fn capture_travels_back_through_a_chain_longer_than_one_thread_share() {
    let n = 400;
    let mut m = Module::default();
    for i in 0..n {
        let next = format!("f{}", i + 1);
        m.funcs.push(link(&format!("f{i}"), Some(&next)));
    }
    m.funcs.push(link(&format!("f{n}"), None));
    m.funcs.push(link("loop", Some("loop")));
    m.funcs.push(link("foreign", Some("outside")));
    let table = solve(&m);
    assert!((0..=n).all(|i| table[&format!("f{i}")] == 1));
    assert_eq!(table["loop"], 0);
    assert_eq!(table["foreign"], 1);
}
