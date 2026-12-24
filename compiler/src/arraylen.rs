// SPDX-License-Identifier: MPL-2.0
//! `[T; N]`, `[T; N * 2]`, `[T; geo.N]`: an array length named by constants.
//!
//! The number is part of the type, so it has to be known while PARSING (generic
//! instance names carry it). All files are lexed before the first one is
//! parsed: `prescan` notes where each top-level `const` and `import` stands,
//! `eval` parses the value of a named constant from there on demand.
//! Twin: `lib/firnc1/arraylen.fi`.

use crate::ast::{BinOp, Expr, ExprKind, UnOp};
use crate::diag::Diags;
use crate::fx::HashMap;
use crate::lexer::{TokKind, Token};
use std::cell::RefCell;
use std::rc::Rc;

/// Stops `const A = B` / `const B = A` cycles.
const MAX_DEPTH: u32 = 32;

struct FileConsts {
    toks: Rc<Vec<Token>>,
    stem: String,
    /// constant name -> index of the first token of its value
    consts: HashMap<String, usize>,
    /// import alias -> last path part (the stem of the imported file)
    imports: HashMap<String, String>,
}

thread_local! {
    static FILES: RefCell<HashMap<u32, FileConsts>> = RefCell::new(HashMap::default());
}

pub(crate) fn reset() {
    FILES.with(|f| f.borrow_mut().clear());
}

pub(crate) fn prescan(file: u32, stem: &str, toks: &Rc<Vec<Token>>) {
    let mut consts = HashMap::default();
    let mut imports = HashMap::default();
    let mut depth = 0i32;
    for (i, t) in toks.iter().enumerate() {
        match t.kind {
            TokKind::LBrace => depth += 1,
            TokKind::RBrace => depth -= 1,
            TokKind::KwImport => note_import(&toks[i + 1..], &mut imports),
            // behind `[` or `,` it is a constant PARAMETER, not a declaration
            TokKind::KwConst if depth == 0 && !matches!(i.checked_sub(1).map(|p| &toks[p].kind), Some(TokKind::LBracket | TokKind::Comma)) => {
                note_const(toks, i + 1, &mut consts)
            }
            _ => {}
        }
    }
    let entry = FileConsts { toks: toks.clone(), stem: stem.to_string(), consts, imports };
    FILES.with(|f| f.borrow_mut().insert(file, entry));
}

/// `name : type = value`, the tokens behind `const`.
fn note_const(toks: &[Token], at: usize, consts: &mut HashMap<String, usize>) {
    let Some(TokKind::Ident(name)) = toks.get(at).map(|t| &t.kind) else { return };
    let value = toks[at..].iter().take(32).position(|t| t.kind == TokKind::Assign);
    if let Some(p) = value {
        consts.insert(name.clone(), at + p + 1);
    }
}

/// `a.b.c [as d]`, the tokens behind `import`.
fn note_import(rest: &[Token], imports: &mut HashMap<String, String>) {
    let mut last = None;
    let mut i = 0;
    while let Some(TokKind::Ident(n)) = rest.get(i).map(|t| &t.kind) {
        last = Some(n.clone());
        if rest.get(i + 1).map(|t| &t.kind) != Some(&TokKind::Dot) {
            break;
        }
        i += 2;
    }
    let Some(stem) = last else { return };
    let chosen = match (rest.get(i + 1).map(|t| &t.kind), rest.get(i + 2).map(|t| &t.kind)) {
        (Some(TokKind::KwAs), Some(TokKind::Ident(a))) => a.clone(),
        _ => stem.clone(),
    };
    imports.insert(chosen, stem);
}

/// Is `name` (or `module.name`) a constant a length or a constant argument can use?
pub(crate) fn names_constant(file: u32, module: Option<&str>, name: &str) -> bool {
    FILES.with(|f| {
        let files = f.borrow();
        let Some(here) = files.get(&file) else { return false };
        match module {
            None => here.consts.contains_key(name),
            Some(m) => here.imports.get(m).is_some_and(|stem| {
                files.values().any(|c| &c.stem == stem && c.consts.contains_key(name))
            }),
        }
    })
}

/// The value of the length expression `e`, written in file `file`.
pub(crate) fn eval(file: u32, e: &Expr) -> Result<u64, String> {
    let v = value(file, e, 0)?;
    u64::try_from(v).map_err(|_| format!("an array length cannot be negative ({})", v))
}

fn value(file: u32, e: &Expr, depth: u32) -> Result<i128, String> {
    let no = || "an array length must be an integer constant: literals, 'const' names and operators".to_string();
    if depth > MAX_DEPTH {
        return Err("the constants of this array length refer to each other".to_string());
    }
    let next = |x: &Expr| value(file, x, depth + 1);
    match &e.kind {
        ExprKind::Int(v) => Ok(*v),
        ExprKind::Ident(n) => match n.split_once('.') {
            Some((module, name)) => imported(file, module, name, depth),
            None => named(file, n, depth),
        },
        ExprKind::Field(base, name, _) => match &base.kind {
            ExprKind::Ident(module) => imported(file, module, name, depth),
            _ => Err(no()),
        },
        ExprKind::Cast(inner, _) => next(inner),
        ExprKind::Unary(UnOp::Neg, inner) => next(inner).map(|v| -v),
        ExprKind::Binary(op, a, b) => {
            let (a, b) = (next(a)?, next(b)?);
            arith(*op, a, b).ok_or_else(|| "this array length overflows or divides by zero".to_string())
        }
        _ => Err(no()),
    }
}

fn arith(op: BinOp, a: i128, b: i128) -> Option<i128> {
    match op {
        BinOp::Add => a.checked_add(b),
        BinOp::Sub => a.checked_sub(b),
        BinOp::Mul => a.checked_mul(b),
        BinOp::Div => a.checked_div(b),
        BinOp::Rem => a.checked_rem(b),
        BinOp::And => Some(a & b),
        BinOp::Or => Some(a | b),
        BinOp::Xor => Some(a ^ b),
        BinOp::Shl => u32::try_from(b).ok().and_then(|b| a.checked_shl(b)),
        BinOp::Shr => u32::try_from(b).ok().and_then(|b| a.checked_shr(b)),
        _ => None,
    }
}

fn imported(file: u32, module: &str, name: &str, depth: u32) -> Result<i128, String> {
    let target = FILES.with(|f| {
        let files = f.borrow();
        let stem = files.get(&file)?.imports.get(module)?;
        files.iter().find(|(_, c)| &c.stem == stem && c.consts.contains_key(name)).map(|(id, _)| *id)
    });
    match target {
        Some(id) => named(id, name, depth),
        None => Err(format!("'{}.{}' is not a constant of an imported module", module, name)),
    }
}

/// Parses and evaluates the value of the constant `name` of file `file`.
fn named(file: u32, name: &str, depth: u32) -> Result<i128, String> {
    let found = FILES.with(|f| {
        let files = f.borrow();
        let c = files.get(&file)?;
        Some((c.toks.clone(), *c.consts.get(name)?))
    });
    let Some((toks, at)) = found else {
        return Err(format!("'{}' is not a constant of this file", name));
    };
    // messages about the value come from the declaration itself
    let mut scratch = Diags::new("", "");
    let e = crate::parser::expr_at(&toks, at, file, &mut scratch);
    value(file, &e, depth + 1)
}
