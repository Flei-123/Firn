// SPDX-License-Identifier: MPL-2.0
//! Canonical rendering of **memory layout and calling convention** — the
//! yardstick for `lib/firnc1/types.fi`.
//!
//! ## Why a rendering of its own
//!
//! Layout and ABI are the places where a compiler turns quietly wrong: one
//! field offset off by a bit, one aggregate held in registers rather than in
//! memory — and the program runs, just wrongly. Comparing two independent
//! implementations is worth more here than any test case somebody dreams up.
//!
//! ## Resolution just like the Firn version
//!
//! Resolved is **the root file only**: base types, pointers, arrays and the
//! structs declared by this file. A type name that is missing here
//! (say `rt.Buf` from another module) turns into the placeholder `?` with
//! size 0 and alignment 1 — both implementations do the same, so that the
//! comparison stays exact rather than failing over an artificial uncertainty.

use crate::abi::{self, ArgClass};
use crate::ast::{Program, TypeExpr};
use crate::diag::Diags;
use crate::types::{Type, TypeCtx};
use crate::fx::HashMap;

pub fn render(p: &Program, dg: &mut Diags) -> String {
    // 1. Register the structs (order = declaration order).
    let mut tcx = TypeCtx::new();
    let mut idx: HashMap<String, usize> = HashMap::default();
    for s in &p.structs {
        let i = tcx.declare(&s.name);
        let la = crate::layout_attrs::read(s, dg);
        tcx.structs[i].packed = la.packed;
        tcx.structs[i].min_align = la.min_align;
        idx.insert(s.name.clone(), i);
    }
    // 2. Resolve the fields. A struct may contain one declared LATER in the
    //    file (the real checker lays out in dependency order), so the layout
    //    is computed depth first: contained structs are settled before the
    //    struct that holds them. Pointers and fn types break the dependency.
    let mut resolved: Vec<Option<Vec<(String, Type)>>> = vec![None; tcx.structs.len()];
    for s in &p.structs {
        let i = match idx.get(&s.name) {
            Some(i) => *i,
            None => continue,
        };
        let fs: Vec<(String, Type)> = s
            .fields
            .iter()
            .map(|(n, t, _)| (n.clone(), resolve(t, &idx)))
            .collect();
        resolved[i] = Some(fs);
    }
    let mut state = vec![0u8; tcx.structs.len()]; // 0 new, 1 on the path, 2 done
    for s in &p.structs {
        if let Some(i) = idx.get(&s.name) {
            lay_out(*i, &mut resolved, &mut state, &mut tcx);
        }
    }

    let mut o = String::from("(layout\n");
    for s in &p.structs {
        let i = match idx.get(&s.name) {
            Some(i) => *i,
            None => continue,
        };
        let d = &tcx.structs[i];
        o.push_str(&format!(
            "  (struct {} size {} align {}",
            d.name, d.size, d.align
        ));
        for f in &d.fields {
            o.push_str(&format!(
                " (field {} offset {} size {} align {} type {})",
                f.name,
                f.offset,
                tcx.size_of(&f.ty),
                tcx.align_of(&f.ty),
                tyname(&f.ty, &tcx)
            ));
        }
        o.push_str(")\n");
    }
    for f in &p.funcs {
        o.push_str(&format!("  (fn {}", f.name));
        for pa in &f.params {
            let t = resolve(&pa.ty, &idx);
            o.push_str(&format!(
                " (arg {} size {} class {})",
                tyname(&t, &tcx),
                tcx.size_of(&t),
                class_of(&t, &tcx)
            ));
        }
        let rt = match &f.ret {
            Some(t) => resolve(t, &idx),
            None => Type::Void,
        };
        o.push_str(&format!(
            " (ret {} size {} class {} sret {})",
            tyname(&rt, &tcx),
            tcx.size_of(&rt),
            class_of(&rt, &tcx),
            if abi::ret_needs_sret(&rt, &tcx) { 1 } else { 0 }
        ));
        o.push_str(")\n");
    }
    o.push_str(")\n");
    o
}

/// How a `v128` travels is internal to each compiler (firnc0: `xmm` registers, firnc1: by
/// address) and their objects are never linked together: only size and alignment are compared.
fn class_of(t: &Type, tcx: &TypeCtx) -> String {
    match t {
        Type::V128 => "own".to_string(),
        _ => class(abi::classify(t, tcx)),
    }
}

/// **ROUND 71** — the class is written per eightbyte. `int1`/`int2` keep
/// their old spelling on purpose, so that every dump of a program without
/// floating point stays character for character what it was; only where an
/// SSE eightbyte really occurs does a new word appear (`sse`, `int+sse`).
fn class(c: ArgClass) -> String {
    match c {
        ArgClass::Memory => "mem".to_string(),
        ArgClass::Regs { n, w } => {
            let ws = &w[..(n as usize).min(2)];
            if ws.iter().all(|x| *x == crate::abi::Word::Int) {
                return format!("int{}", n);
            }
            let names: Vec<&str> = ws
                .iter()
                .map(|x| match x {
                    crate::abi::Word::Int => "int",
                    crate::abi::Word::Sse => "sse",
                })
                .collect();
            names.join("+")
        }
    }
}

/// Depth first: settle the structs that `i` holds by value, then `i` itself.
fn lay_out(
    i: usize,
    resolved: &mut Vec<Option<Vec<(String, Type)>>>,
    state: &mut Vec<u8>,
    tcx: &mut TypeCtx,
) {
    if state[i] != 0 {
        return;
    }
    state[i] = 1;
    let fields = match resolved[i].take() {
        Some(f) => f,
        None => {
            state[i] = 2;
            return;
        }
    };
    let mut deps: Vec<usize> = Vec::new();
    for (_, t) in &fields {
        value_deps(t, &mut deps);
    }
    for d in deps {
        lay_out(d, resolved, state, tcx);
    }
    tcx.set_fields(i, fields);
    state[i] = 2;
}

fn value_deps(t: &Type, out: &mut Vec<usize>) {
    match t {
        Type::Struct(i) => out.push(*i),
        Type::Array(e, _) => value_deps(e, out),
        _ => {}
    }
}

fn resolve(t: &TypeExpr, idx: &HashMap<String, usize>) -> Type {
    match t {
        TypeExpr::Ptr { mutable, reference, inner, .. } => {
            Type::Ptr { mutable: *mutable, reference: *reference, inner: Box::new(resolve(inner, idx)) }
        }
        TypeExpr::Array { elem, len, .. } => Type::Array(Box::new(resolve(elem, idx)), *len),
        TypeExpr::Fn { params, ret, .. } => Type::Fn {
            params: params.iter().map(|x| resolve(x, idx)).collect(),
            ret: Box::new(match ret {
                Some(r) => resolve(r, idx),
                None => Type::Void,
            }),
        },
        // Round TUPLES: the type checker makes the struct of a tuple when it
        // meets the type; this yardstick resolves the declarations of the
        // root file only, and `lib/firnc1/types.fi` does the same -- both
        // say `?`, so the comparison stays exact.
        TypeExpr::Tuple(..) => Type::Error,
        // ROUND 70: the second spelling folds onto the canonical name.
        TypeExpr::Named(n, _) => match crate::types::canon_name(n.as_str()) {
            "i8" => Type::I8,
            "i16" => Type::I16,
            "i32" => Type::I32,
            "i64" => Type::I64,
            "u8" => Type::U8,
            "u16" => Type::U16,
            "u32" => Type::U32,
            "u64" => Type::U64,
            "usize" => Type::Usize,
            "isize" => Type::Isize,
            "bool" => Type::Bool,
            "char" => Type::Char,
            "f64" => Type::F64,
            "f32" => Type::F32,
            "v128" => Type::V128,
            other => match idx.get(other) {
                Some(i) => Type::Struct(*i),
                None => Type::Error,
            },
        },
    }
}

fn tyname(t: &Type, tcx: &TypeCtx) -> String {
    match t {
        Type::F32 => "f32".into(),
        Type::I8 => "i8".into(),
        Type::I16 => "i16".into(),
        Type::I32 => "i32".into(),
        Type::I64 => "i64".into(),
        Type::U8 => "u8".into(),
        Type::U16 => "u16".into(),
        Type::U32 => "u32".into(),
        Type::U64 => "u64".into(),
        Type::Usize => "usize".into(),
        Type::Isize => "isize".into(),
        Type::Bool => "bool".into(),
        Type::Char => "char".into(),
        Type::F64 => "f64".into(),
        Type::V128 => "v128".into(),
        Type::Void => "void".into(),
        Type::UntypedInt => "untyped".into(),
        Type::Error => "?".into(),
        Type::Ptr { mutable, reference, inner } => format!(
            "(ptr {} {})",
            if *reference { "ref" } else if *mutable { "mut" } else { "const" },
            tyname(inner, tcx)
        ),
        Type::Array(e, n) => format!("(arr {} {})", n, tyname(e, tcx)),
        Type::Struct(i) => tcx
            .structs
            .get(*i)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "?".to_string()),
        // Round 58: a function value. One word wide, so it lands in the
        // integer class like every pointer; the rendering names the
        // signature, so that a wrong arity shows up in the comparison.
        Type::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(|x| tyname(x, tcx)).collect();
            format!("(fn ({}) {})", ps.join(" "), tyname(ret, tcx))
        }
    }
}
