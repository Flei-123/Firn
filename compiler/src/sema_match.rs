// SPDX-License-Identifier: MPL-2.0
//! Sum types (`enum`) and pattern matching (`match`) — SPEC §6.3, `L4`.
//!
//! This file belongs to the module `types`. It holds
//!  * the parser extensions (as `impl` on `parser::Parser`, wired up to the
//!    `// HOOK types` lines in `parser.rs`),
//!  * the registration of the enums at the type context,
//!  * the type check of the patterns and
//!  * the **exhaustiveness check at compile time**
//!    (`check_exhaustive`) — a missing case is a hard ERROR with line and
//!    column that states the missing variant, not a warning.
//!
//! ## Memory layout of one enum (binding)
//!
//! ```text
//! offset 0        : __tag : u32      (variant number, 0-based, declaration order)
//! offset payload_off : payload data of the respective variant
//! ```
//!
//! `payload_off = round_up(4, payload_align)`, where `payload_align` is the
//! largest alignment of all payload fields (at least 1). The payload fields
//! of one variant sit one after another with natural alignment, in
//! declaration order; the regions of **different** variants overlap (a true
//! union). Size of the enum =
//! `round_up(payload_off + max_variant_size, align)`,
//! `align = max(4, payload_align)`.
//!
//! Technically the enum is entered as a struct with the fields `__tag` and
//! `__v<tag>_<i>` in `types::TypeCtx`; the offsets are computed here, not by
//! `TypeCtx::set_fields`.

use std::cell::RefCell;
use crate::fx::HashMap;

use crate::ast::{Block, Expr, ExprKind, Stmt, TypeExpr};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::match_pattern::Pattern;
use crate::match_shape::TagSlot;
use crate::parser::Parser;
use crate::sema::Checker;
use crate::types::{round_up, Field, StructDef, Type};

/// Prefix of the internal call names for `match` statements. It contains `#`,
/// so it can never be an identifier out of the source text.
pub(crate) const MATCH_PREFIX: &str = "__match#";

// ----------------------------------------------------------------- Data model

#[derive(Clone, Debug)]
pub(crate) struct VariantDef {
    pub(crate) name: String,
    pub(crate) tag: i128,
    /// payload types as written
    pub(crate) field_tys: Vec<TypeExpr>,
    /// resolved payload types (after `layout_enums`)
    pub(crate) fields: Vec<Type>,
    /// byte offsets of the payload fields (after `layout_enums`)
    pub(crate) offsets: Vec<u64>,
}

#[derive(Clone, Debug)]
pub(crate) struct EnumDef {
    pub(crate) name: String,
    pub(crate) base: Option<String>,
    pub(crate) span: Span,
    pub(crate) variants: Vec<VariantDef>,
    /// Index into `TypeCtx::structs`
    pub(crate) struct_idx: usize,
    pub(crate) size: u64,
    pub(crate) align: u64,
    /// where the variant number lies; `None` for a type with one constructor
    pub(crate) tag_slot: Option<TagSlot>,
}

impl EnumDef {
    pub(crate) fn variant(&self, name: &str) -> Option<&VariantDef> {
        self.variants.iter().find(|v| v.name == name)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Arm {
    pub(crate) pat: Pattern,
    pub(crate) body: Block,
    /// The first `guard_len` statements of `body` are the guard: the last of
    /// them is its condition. Kept in the body so that every pass which walks
    /// the arms also sees the guard, in the scope of the bindings.
    pub(crate) guard_len: usize,
    pub(crate) span: Span,
}

impl Arm {
    /// The guard: the statements that prepare it, and its condition.
    pub(crate) fn guard(&self) -> Option<(&[Stmt], &Expr)> {
        match self.body.stmts.get(..self.guard_len)?.split_last()? {
            (Stmt::Expr(cond), prepare) => Some((prepare, cond)),
            _ => None,
        }
    }

    /// The body without the guard.
    pub(crate) fn action(&self) -> std::borrow::Cow<'_, Block> {
        if self.guard_len == 0 {
            return std::borrow::Cow::Borrowed(&self.body);
        }
        let stmts = self.body.stmts[self.guard_len..].to_vec();
        std::borrow::Cow::Owned(Block { stmts, span: self.body.span, end: self.body.end })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MatchInfo {
    pub(crate) subject: Expr,
    pub(crate) arms: Vec<Arm>,
    pub(crate) span: Span,
    pub(crate) kind: MatchKind,
    pub(crate) origin: MatchOrigin,
}

/// Which construct wrote this match: they differ in what counts as an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchOrigin {
    Match,
    /// `if let` / `while let`: the last arm takes what the pattern does not
    IfLet,
    /// `let p = e else { .. }`: the last arm must leave
    LetElse,
    /// the check of a `let p = e` or `for p in` head: the pattern must not fail
    Let,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchKind {
    Stmt,
    Value,
    Block,
}

#[derive(Default)]
struct Registry {
    enums: Vec<EnumDef>,
    by_name: HashMap<String, usize>,
    by_struct: HashMap<usize, usize>,
    matches: Vec<MatchInfo>,
    fresh: crate::fx::HashSet<usize>,
}

thread_local! {
    static REG: RefCell<Registry> = RefCell::new(Registry::default());
}

/// Resets all registrations (one per compilation).
pub(crate) fn hook_reset() {
    REG.with(|r| *r.borrow_mut() = Registry::default());
    crate::sema_generic::reset();
    crate::generic_enum::reset();
}

pub(crate) fn register_enum(def: EnumDef) -> bool {
    REG.with(|r| {
        let mut reg = r.borrow_mut();
        if reg.by_name.contains_key(&def.name) {
            return false;
        }
        let i = reg.enums.len();
        reg.by_name.insert(def.name.clone(), i);
        reg.enums.push(def);
        true
    })
}

pub(crate) fn enum_count() -> usize {
    REG.with(|r| r.borrow().enums.len())
}

pub(crate) fn enum_at(i: usize) -> Option<EnumDef> {
    REG.with(|r| r.borrow().enums.get(i).cloned())
}

pub(crate) fn enum_by_name(name: &str) -> Option<EnumDef> {
    REG.with(|r| {
        let reg = r.borrow();
        reg.by_name.get(name).and_then(|i| reg.enums.get(*i)).cloned()
    })
    .or_else(|| crate::errors::set_view_by_name(name))
}

pub(crate) fn enum_by_struct(idx: usize) -> Option<EnumDef> {
    REG.with(|r| {
        let reg = r.borrow();
        reg.by_struct.get(&idx).and_then(|i| reg.enums.get(*i)).cloned()
    })
    // HOOK fehlerunionen: error sets and unions seen as enums (errors/declare.rs)
    .or_else(|| crate::errors::enum_view(idx))
}

pub(crate) fn is_enum_name(name: &str) -> bool {
    REG.with(|r| r.borrow().by_name.contains_key(name))
}

pub(crate) fn match_info(idx: usize) -> Option<MatchInfo> {
    REG.with(|r| r.borrow().matches.get(idx).cloned())
}

/// Looks at a `match` without copying its arms. `f` must not register a new one.
pub(crate) fn with_match<R>(idx: usize, f: impl FnOnce(&MatchInfo) -> R) -> Option<R> {
    REG.with(|r| r.borrow().matches.get(idx).map(f))
}

/// `// HOOK types` for the module system (`modules.rs`): the body blocks of
/// the `match` cases do NOT sit in the AST but in this registry. So that the
/// module system can rewrite the names in them just like in the rest of the
/// AST, an entry is taken out and put back after the rewrite.
pub(crate) fn take_match(idx: usize) -> Option<MatchInfo> {
    REG.with(|r| r.borrow().matches.get(idx).cloned())
}

/// Counterpart to `take_match`.
pub(crate) fn put_match(idx: usize, m: MatchInfo) {
    REG.with(|r| {
        let mut reg = r.borrow_mut();
        if let Some(slot) = reg.matches.get_mut(idx) {
            *slot = m;
        }
    })
}

pub(crate) fn push_fresh_match(info: MatchInfo) -> usize {
    REG.with(|r| {
        let mut reg = r.borrow_mut();
        reg.matches.push(info);
        let idx = reg.matches.len() - 1;
        reg.fresh.insert(idx);
        idx
    })
}

pub(crate) fn take_fresh(idx: usize) -> bool {
    REG.with(|r| r.borrow_mut().fresh.remove(&idx))
}

pub(crate) fn match_index_of(name: &str) -> Option<usize> {
    name.strip_prefix(MATCH_PREFIX).and_then(|s| s.parse::<usize>().ok())
}

// ------------------------------------------------------------- Parser hooks

impl<'a> Parser<'a> {
    fn tk(&self, off: usize) -> TokKind {
        match self.toks.get(self.pos + off) {
            Some(t) => t.kind.clone(),
            None => TokKind::Eof,
        }
    }

    fn tspan(&self, off: usize) -> Span {
        match self.toks.get(self.pos + off) {
            Some(t) => t.span,
            None => Span::none(),
        }
    }

    /// Do the tokens `off` and `off+1` stand right next to each other?
    fn adjacent(&self, off: usize) -> bool {
        let a = self.tspan(off);
        let b = self.tspan(off + 1);
        a.line == b.line && a.col + a.len == b.col
    }

    /// `::`
    pub(crate) fn types_at_colon2(&self, off: usize) -> bool {
        self.tk(off) == TokKind::Colon && self.tk(off + 1) == TokKind::Colon && self.adjacent(off)
    }

    /// `=>`
    pub(crate) fn types_at_fat_arrow(&self) -> bool {
        self.tk(0) == TokKind::Assign && self.tk(1) == TokKind::Gt && self.adjacent(0)
    }

    pub(crate) fn types_eat_colon2(&mut self) {
        self.bump();
        self.bump();
    }

    /// Enum declaration: `enum E { A, B(i32), C(Point, bool) }`
    fn types_enum_decl(&mut self) {
        let start = self.bump(); // 'enum'
        let (name, nspan) = match self.ident("after 'enum'") {
            Some(x) => x,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        let tparams = if self.at(&TokKind::LBracket) {
            match self.generic_params() {
                Some(mut p) => {
                    self.where_params(&mut p, "enum");
                    Some(p)
                }
                None => {
                    self.recovering = false;
                    self.sync_item();
                    return;
                }
            }
        } else {
            None
        };
        if !self.expect(TokKind::LBrace, "after the name of the enum") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        if tparams.is_some() {
            crate::sema_generic::enter_template();
        }
        let mut variants: Vec<VariantDef> = Vec::new();
        loop {
            while self.eat(&TokKind::Comma) {}
            if self.at(&TokKind::RBrace) || self.at_eof() {
                break;
            }
            let before = self.pos;
            let (vname, vspan) = match self.ident("for a variant of the enum") {
                Some(x) => x,
                None => break,
            };
            let mut field_tys = Vec::new();
            if self.eat(&TokKind::LParen) {
                loop {
                    if self.at(&TokKind::RParen) || self.at_eof() {
                        break;
                    }
                    let b2 = self.pos;
                    match self.parse_type() {
                        Some(t) => field_tys.push(t),
                        None => break,
                    }
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                    if self.pos == b2 {
                        self.bump();
                    }
                }
                self.close(TokKind::RParen, "after the payload of a variant");
            }
            if variants.iter().any(|v| v.name == vname) {
                self.dg.error(
                    vspan,
                    format!("variant '{}' is already declared in enum '{}'", vname, name),
                );
            } else {
                let tag = variants.len() as i128;
                variants.push(VariantDef {
                    name: vname,
                    tag,
                    field_tys,
                    fields: Vec::new(),
                    offsets: Vec::new(),
                });
            }
            if self.pos == before {
                self.bump();
            }
        }
        let end = self.span();
        self.close(TokKind::RBrace, "at the end of the enum");
        self.recovering = false;
        if tparams.is_some() {
            crate::sema_generic::leave_template();
        }
        if variants.is_empty() {
            self.dg.error(
                nspan,
                format!("enum '{}' has no variant", name),
            );
            return;
        }
        let def = EnumDef {
            name: name.clone(),
            base: None,
            span: Parser::join(start, end),
            variants,
            struct_idx: usize::MAX,
            size: 0,
            align: 1,
            tag_slot: Some(TagSlot { offset: 0, ty: Type::U32 }),
        };
        let duplicate = match tparams {
            Some(params) => {
                crate::sema_generic::register_struct_name(&name);
                let tpl = crate::generic_enum::EnumTemplate { params, def };
                !crate::generic_enum::add_template(&name, tpl)
            }
            None => !register_enum(def),
        };
        if duplicate {
            self.dg
                .error(nspan, format!("enum '{}' is already declared", name));
        }
    }

    /// `match subject { pattern => { .. } .. }` as a statement.
    fn types_match_stmt(&mut self) -> Stmt {
        let start = self.span();
        match self.types_match(MatchKind::Stmt) {
            Some(e) => Stmt::Expr(e),
            None => Stmt::Error(start),
        }
    }

    pub(crate) fn types_match_call(&mut self, info: MatchInfo) -> Expr {
        let span = info.span;
        let idx = REG.with(|r| {
            let mut reg = r.borrow_mut();
            reg.matches.push(info);
            reg.matches.len() - 1
        });
        let name = format!("{}{}", MATCH_PREFIX, idx);
        self.mk(span, ExprKind::Call(name, Vec::new(), span))
    }

}

/// `// HOOK types` in `parser.rs::program` — enums and generic
/// templates at top level.
pub(crate) fn hook_item(p: &mut Parser) -> bool {
    if matches!(p.kind(), TokKind::KwEnum) {
        p.types_enum_decl();
        return true;
    }
    crate::sema_generic::hook_item(p)
}

/// `// HOOK types` in `parser.rs::stmt_inner` — `match` statement.
pub(crate) fn hook_stmt(p: &mut Parser) -> Option<Stmt> {
    if matches!(p.kind(), TokKind::KwMatch) {
        return Some(p.types_match_stmt());
    }
    None
}

/// `// HOOK types` in `parser.rs::primary` — `Enum::Variant(..)` and `match` as a value.
pub(crate) fn hook_primary(p: &mut Parser) -> Option<Expr> {
    if matches!(p.kind(), TokKind::KwMatch) {
        let start = p.span();
        return Some(match p.types_match(MatchKind::Value) {
            Some(e) => e,
            None => p.broken_expr(start),
        });
    }
    if let TokKind::Ident(name) = p.kind().clone() {
        if p.types_at_colon2(1) && matches!(p.tk(3), TokKind::Ident(_)) {
            let sp = p.bump();
            return ctor_tail(p, name, sp);
        }
    }
    crate::sema_generic::hook_primary(p)
}

/// `::Variant(args)` behind the enum name `ename` (cursor at the `::`).
pub(crate) fn ctor_tail(p: &mut Parser, ename: String, sp: Span) -> Option<Expr> {
    p.types_eat_colon2();
    let (vname, vspan) = p.ident("after '::'")?;
    let full = format!("{}::{}", ename, vname);
    let mut args = Vec::new();
    let mut end = vspan;
    if p.at(&TokKind::LParen) {
        p.bump();
        let (a, e) = p.call_args("after the payload of the variant");
        args = a;
        end = e;
    }
    let span = Parser::join(sp, end);
    Some(p.mk(span, ExprKind::Call(full, args, span)))
}

// ------------------------------------------- Registration at the type context

/// `// HOOK types` in `sema::run` (before `collect_structs`): registers
/// the names of all enums, so that structs and functions can refer to them.
pub(crate) fn declare_enums(ck: &mut Checker) {
    let n = enum_count();
    for i in 0..n {
        let def = match enum_at(i) {
            Some(d) => d,
            None => continue,
        };
        if ck.tcx.lookup(&def.name).is_some() {
            ck.dg
                .error(def.span, format!("type '{}' is already declared", def.name));
            continue;
        }
        let idx = ck.tcx.declare(&def.name);
        REG.with(|r| {
            let mut reg = r.borrow_mut();
            if let Some(d) = reg.enums.get_mut(i) {
                d.struct_idx = idx;
            }
            reg.by_struct.insert(idx, i);
        });
    }
}

/// `// HOOK types` in `sema::run` (after `collect_structs`): computes the
/// layout of every enum and enters it as a struct layout.
pub(crate) fn layout_enums(ck: &mut Checker, prog: &crate::ast::Program) {
    if enum_count() == 0 {
        return;
    }
    // Enums may (as yet) not sit by value inside a struct:
    // the struct layouts are settled by that point already.
    for s in &prog.structs {
        for (fname, te, span) in &s.fields {
            if let Some(n) = value_named(te) {
                if is_enum_name(&n) {
                    ck.dg.error_note(
                        *span,
                        format!(
                            "field '{}' has the enum type '{}' — that is not supported in this stage",
                            fname, n
                        ),
                        "use a pointer ('*mut T') to the enum",
                    );
                }
            }
        }
    }

    // Ordered by dependency (one enum can contain another by value).
    // Cycles are an error.
    let n = enum_count();
    let mut deps: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut defs: Vec<EnumDef> = Vec::with_capacity(n);
    for i in 0..n {
        let d = match enum_at(i) {
            Some(d) => d,
            None => continue,
        };
        for v in &d.variants {
            for te in &v.field_tys {
                if let Some(name) = value_named(te) {
                    if let Some(j) = REG.with(|r| r.borrow().by_name.get(&name).copied()) {
                        deps[i].push(j);
                    }
                }
            }
        }
        defs.push(d);
    }
    let mut state = vec![0u8; n];
    let mut order: Vec<usize> = Vec::new();
    let mut bad: Vec<usize> = Vec::new();
    for i in 0..n {
        toposort(i, &deps, &mut state, &mut order, &mut bad);
    }
    for i in &bad {
        if let Some(d) = defs.get(*i) {
            ck.dg.error_note(
                d.span,
                format!("enum '{}' contains itself (directly or indirectly)", d.name),
                "use a pointer there, e.g. '*mut T'",
            );
        }
    }

    for i in order {
        if bad.contains(&i) {
            continue;
        }
        let mut d = match defs.get(i).cloned() {
            Some(d) => d,
            None => continue,
        };
        if d.struct_idx == usize::MAX {
            continue;
        }
        // 1. resolve payload types, determine alignment
        let mut payload_align: u64 = 1;
        let mut resolved: Vec<Vec<Type>> = Vec::new();
        for v in &d.variants {
            let mut tys = Vec::new();
            for te in &v.field_tys {
                let t = ck.resolve_ty(te);
                if matches!(t, Type::Void) {
                    ck.dg.error(te.span(), "the payload of a variant cannot have the type '()'");
                }
                let a = ck.tcx.align_of(&t).max(1);
                if a > payload_align {
                    payload_align = a;
                }
                tys.push(t);
            }
            resolved.push(tys);
        }
        let payload_off = round_up(4, payload_align);
        // 2. offsets per variant (variants overlap)
        let mut max_end = payload_off;
        let mut fields: Vec<Field> = vec![Field {
            name: "__tag".to_string(),
            ty: Type::U32,
            offset: 0,
        }];
        for (vi, tys) in resolved.iter().enumerate() {
            let mut off = payload_off;
            let mut offsets = Vec::new();
            for (fi, t) in tys.iter().enumerate() {
                let a = ck.tcx.align_of(t).max(1);
                let sz = ck.tcx.size_of(t);
                off = round_up(off, a);
                offsets.push(off);
                fields.push(Field {
                    name: format!("__v{}_{}", vi, fi),
                    ty: t.clone(),
                    offset: off,
                });
                off += sz;
            }
            if off > max_end {
                max_end = off;
            }
            if let Some(v) = d.variants.get_mut(vi) {
                v.fields = tys.clone();
                v.offsets = offsets;
            }
        }
        let align = payload_align.max(4);
        let size = round_up(max_end, align).max(align);
        d.size = size;
        d.align = align;
        if let Some(sd) = ck.tcx.structs.get_mut(d.struct_idx) {
            *sd = StructDef {
                name: d.name.clone(),
                fields,
                size,
                align,
                            must_consume: false,
                packed: false,
                min_align: 1,
            };
        }
        REG.with(|r| {
            let mut reg = r.borrow_mut();
            if let Some(slot) = reg.enums.get_mut(i) {
                *slot = d.clone();
            }
        });
    }
}

/// Name of a type, if it is contained BY VALUE (pointers are not).
fn value_named(te: &TypeExpr) -> Option<String> {
    match te {
        TypeExpr::Named(n, _) => Some(n.clone()),
        TypeExpr::Array { elem, .. } => value_named(elem),
        TypeExpr::Ptr { .. } => None,
        // Round 58: a function value is one word, not a struct by value.
        TypeExpr::Fn { .. } => None,
        // Round TUPLES: not followed (a cycle through a tuple is found by the
        // struct check once the tuple is a struct).
        TypeExpr::Tuple(..) => None,
    }
}

fn toposort(i: usize, deps: &[Vec<usize>], state: &mut Vec<u8>, order: &mut Vec<usize>, bad: &mut Vec<usize>) {
    match state.get(i) {
        Some(2) | None => return,
        Some(1) => {
            if !bad.contains(&i) {
                bad.push(i);
            }
            return;
        }
        _ => {}
    }
    state[i] = 1;
    for j in deps.get(i).map(|v| v.as_slice()).unwrap_or(&[]) {
        toposort(*j, deps, state, order, bad);
        if bad.contains(j) && !bad.contains(&i) {
            bad.push(i);
        }
    }
    state[i] = 2;
    order.push(i);
}

// -------------------------------------------------------------- Type check

/// `// HOOK types` in `sema::stmt_returns`: does a `match` return on
/// every path? The pattern match has been checked by that point, so it is
/// exhaustive — it suffices that every case returns.
pub(crate) fn match_returns(e: &Expr) -> bool {
    let idx = match &e.kind {
        ExprKind::Call(name, _, _) => match match_index_of(name) {
            Some(i) => i,
            None => return false,
        },
        _ => return false,
    };
    let mi = match match_info(idx) {
        Some(m) => m,
        None => return false,
    };
    !mi.arms.is_empty() && mi.arms.iter().all(|a| crate::sema::block_returns(&a.body))
}

/// `// HOOK types` in `sema::call`: catches `Enum::Variant(..)` and `match`.
pub(crate) fn hook_call(
    ck: &mut Checker,
    name: &str,
    args: &[Expr],
    nspan: Span,
    espan: Span,
) -> Option<Type> {
    if let Some(idx) = match_index_of(name) {
        let hint = crate::generic_enum::take_hint();
        return Some(check_match(ck, idx, espan, hint));
    }
    if let Some((ename, vname)) = name.split_once("::") {
        let hint = crate::generic_enum::take_hint();
        let fallback = crate::generic_enum::take_fallback();
        return Some(check_ctor(ck, ename, vname, args, nspan, espan, hint, fallback));
    }
    None
}

fn instance_for_hint(ename: &str, hint: Option<Type>) -> Option<EnumDef> {
    let idx = match hint {
        Some(Type::Struct(i)) => i,
        _ => return None,
    };
    enum_by_struct(idx).filter(|d| d.base.as_deref() == Some(ename))
}

pub(crate) fn enum_for_pattern(name: &str, ty: &Type) -> Option<EnumDef> {
    enum_by_name(name).or_else(|| instance_for_hint(name, Some(ty.clone())))
}

fn check_ctor(
    ck: &mut Checker,
    ename: &str,
    vname: &str,
    args: &[Expr],
    nspan: Span,
    espan: Span,
    hint: Option<Type>,
    fallback: Option<String>,
) -> Type {
    let def = match enum_by_name(ename)
        .or_else(|| instance_for_hint(ename, hint))
        .or_else(|| fallback.and_then(|n| enum_by_name(&n)))
    {
        Some(d) => d,
        None => {
            for a in args {
                ck.type_out_expr(a);
            }
            if crate::generic_enum::template(ename).is_some() {
                ck.dg.error_note(
                    nspan,
                    format!("cannot infer the type arguments of the generic enum '{}'", ename),
                    format!("write '{}[T]::{}' or give the value a declared type", ename, vname),
                );
            } else {
                ck.dg.error(nspan, format!("unknown enum '{}'", ename));
            }
            return Type::Error;
        }
    };
    let v = match def.variant(vname) {
        Some(v) => v.clone(),
        None => {
            for a in args {
                ck.type_out_expr(a);
            }
            ck.dg.error_note(
                nspan,
                format!("enum '{}' has no variant '{}'", ename, vname),
                format!("known are: {}", variant_list(&def)),
            );
            return Type::Error;
        }
    };
    if args.len() != v.fields.len() {
        ck.dg.error(
            espan,
            format!(
                "variant '{}::{}' expects {} payload value(s), found {}",
                ename,
                vname,
                v.fields.len(),
                args.len()
            ),
        );
    }
    for (i, a) in args.iter().enumerate() {
        match v.fields.get(i) {
            Some(want) => {
                let got = ck.expr(a, Some(want));
                if !assignable(&got, want) {
                    ck.dg.error(
                        a.span,
                        format!(
                            "payload value {} of '{}::{}' has type {}, expected {}",
                            i + 1,
                            ename,
                            vname,
                            ck.tcx.name_of(&got),
                            ck.tcx.name_of(want)
                        ),
                    );
                }
            }
            None => ck.type_out_expr(a),
        }
    }
    Type::Struct(def.struct_idx)
}

pub(crate) fn variant_list(def: &EnumDef) -> String {
    def.variants
        .iter()
        .map(|v| v.name.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

fn assignable(got: &Type, want: &Type) -> bool {
    if got.is_error() || want.is_error() {
        return true;
    }
    match (got, want) {
        (Type::Ptr { inner: x, .. }, Type::Ptr { inner: y, .. }) => assignable(x, y),
        _ => got == want,
    }
}

fn check_match(ck: &mut Checker, idx: usize, espan: Span, hint: Option<Type>) -> Type {
    let Some(mut mi) = match_info(idx) else {
        ck.dg.error(espan, "internal error: unknown pattern match");
        return Type::Error;
    };
    let sty = ck.expr(&mi.subject, None);
    let subject = subject_type(&mut *ck, &sty, &mi);

    // 1. check patterns, create bindings, check guard and body
    let mut arm_types = crate::sema_matchexpr::ArmTypes::new(mi.kind, hint);
    let mut patterns_fit = true;
    for arm in mi.arms.iter_mut() {
        ck.scopes.push(HashMap::default());
        let errors = ck.dg.count();
        crate::match_check::check(ck, &mut arm.pat, &subject);
        patterns_fit &= ck.dg.count() == errors;
        if let Some((prepare, cond)) = arm.guard() {
            prepare.iter().for_each(|s| ck.check_stmt(s));
            ck.check_cond(cond, "a match guard");
        }
        if mi.kind == MatchKind::Stmt {
            ck.check_block(&arm.action(), true);
        } else {
            arm_types.add(ck, &arm.action());
        }
        ck.scopes.pop();
    }
    put_match(idx, mi.clone());
    check_else_leaves(ck, &mi);

    // 2. reachability and exhaustiveness -- ERRORS, not warnings (SPEC 6.3).
    // A pattern that does not fit would only add noise here.
    if patterns_fit && !subject.is_error() {
        check_reachable(ck, &mi);
        check_covered(ck, &mi, &subject);
    }
    if mi.kind == MatchKind::Stmt {
        Type::Void
    } else {
        arm_types.result()
    }
}

fn check_covered(ck: &mut Checker, mi: &MatchInfo, subject: &Type) {
    let patterns = mi.arms.iter().filter(|a| a.guard_len == 0).map(|a| &a.pat).collect();
    let Err(d) = crate::match_cover::check_exhaustive(&ck.tcx, subject, patterns, mi.span) else { return };
    if mi.origin == MatchOrigin::Let {
        ck.dg.error_note(mi.span, "this pattern can fail", "use 'let .. else' or 'match'");
    } else {
        ck.dg.report(d);
    }
}

/// The `else` block of `let .. else` has no value to go on with.
fn check_else_leaves(ck: &mut Checker, mi: &MatchInfo) {
    let Some(els) = mi.arms.get(1).filter(|_| mi.origin == MatchOrigin::LetElse) else { return };
    if !crate::match_leave::block_leaves(&els.body) {
        ck.dg.error(els.span, "the 'else' block of 'let .. else' must leave (return, break or continue)");
    }
}

/// After an arm that always matches nothing follows.
fn check_reachable(ck: &mut Checker, mi: &MatchInfo) {
    if mi.origin != MatchOrigin::Match {
        return;
    }
    let mut catchall: Option<Span> = None;
    for arm in &mi.arms {
        if let Some(prev) = catchall {
            ck.dg.error_note(
                arm.span,
                "this arm is unreachable",
                format!("an earlier arm in line {} always matches", prev.line),
            );
            return;
        }
        if arm.guard_len == 0 && arm.pat.is_irrefutable() {
            catchall = Some(arm.pat.span());
        }
    }
}

/// The type the patterns are matched against: `match r` with `r: &T` needs no
/// `*`. A raw pointer is not looked through, reading it stays visible as `*p`.
/// Reports a type that cannot be taken apart.
fn subject_type(ck: &mut Checker, ty: &Type, mi: &MatchInfo) -> Type {
    let (ty, raw) = match ty {
        Type::Ptr { inner, .. } if ck.lends(&mi.subject) => ((**inner).clone(), false),
        other => (other.clone(), matches!(other, Type::Ptr { .. })),
    };
    if ty == Type::UntypedInt {
        ck.dg.error_note(
            mi.subject.span,
            "the type of the integer expression in 'match' cannot be inferred",
            "write e.g. 'x as i32'",
        );
        return Type::Error;
    }
    let takes_apart = matches!(ty, Type::Error | Type::Bool | Type::Char | Type::Struct(_) | Type::Array(..)) || ty.is_concrete_int();
    if raw || (!takes_apart && !mi.arms.iter().all(|a| a.pat.is_irrefutable())) {
        let msg = format!("'match' works on enums, tuples, structs, text, integers, char and bool, not on {}", ck.tcx.name_of(&ty));
        ck.dg.error(mi.subject.span, msg);
        return Type::Error;
    }
    ty
}

#[cfg(test)]
mod tests {
    use crate::diag::Diags;

    fn compile(src: &str) -> (String, bool) {
        let mut dg = Diags::new("test.fi", src);
        let toks = crate::lexer::lex(src, &mut dg);
        let mut prog = crate::parser::parse(&toks, &mut dg);
        crate::mono::expand(&mut prog, &mut dg);
        if dg.has_errors() {
            return (dg.render(), false);
        }
        let info = match crate::sema::check(&prog, &mut dg) {
            Some(i) => i,
            None => return (dg.render(), false),
        };
        if dg.has_errors() {
            return (dg.render(), false);
        }
        match crate::lower::lower(&prog, &info, &mut dg) {
            Some(_) => (dg.render(), !dg.has_errors()),
            None => (dg.render(), false),
        }
    }

    #[test]
    fn missing_variant_is_in_error_with_names() {
        let src = "\
enum T { A, B(i32), C }
fn main() -> i32 {
    let t = T::B(3 as i32)
    match t {
        T::A => { }
        T::B(x) => { }
    }
    return 0 as i32
}
";
        let (out, ok) = compile(src);
        assert!(!ok, "an inexhaustive match must be an error:\n{}", out);
        assert!(out.contains("not exhaustive"), "{}", out);
        assert!(out.contains("T::C"), "{}", out);
    }

    #[test]
    fn complete_match_compiled() {
        let src = "\
enum T { A, B(i32) }
fn main() -> i32 {
    var r: i32 = 0 as i32
    let t = T::B(7 as i32)
    match t {
        T::A => { r = 1 as i32 }
        T::B(x) => { r = x }
    }
    return r
}
";
        let (out, ok) = compile(src);
        assert!(ok, "{}", out);
    }

    #[test]
    fn int_match_needs_a_catch_arm() {
        let src = "\
fn main() -> i32 {
    let n: i32 = 3 as i32
    match n {
        0 => { }
        1 => { }
    }
    return 0 as i32
}
";
        let (out, ok) = compile(src);
        assert!(!ok, "{}", out);
        assert!(out.contains("not exhaustive"), "{}", out);
    }

    #[test]
    fn layout_tag_and_payload() {
        let src = "\
enum T { A, B(i64) }
fn main() -> i32 { return 0 as i32 }
";
        let mut dg = Diags::new("test.fi", src);
        let toks = crate::lexer::lex(src, &mut dg);
        let prog = crate::parser::parse(&toks, &mut dg);
        let info = crate::sema::check(&prog, &mut dg).expect("type check");
        let idx = info.tcx.lookup("T").expect("enum T");
        let sd = &info.tcx.structs[idx];
        assert_eq!(sd.field("__tag").expect("tag").offset, 0);
        assert_eq!(sd.field("__v1_0").expect("payload").offset, 8);
        assert_eq!(sd.size, 16);
        assert_eq!(sd.align, 8);
    }
}

/// Payload types of the enums of `file` (`side_decls.rs`). Each definition is
/// copied out, so that the visitor may consult the registry.
pub(crate) fn visit_decls(file: u32, v: &mut dyn crate::side_decls::DeclVisitor) {
    for i in 0..enum_count() {
        let Some(mut def) = enum_at(i).filter(|d| d.span.file == file) else { continue };
        def.variants.iter_mut().flat_map(|x| x.field_tys.iter_mut()).for_each(|t| v.ty(t));
        REG.with(|r| r.borrow_mut().enums[i] = def);
    }
}

/// Names of the enums declared in `file`.
pub(crate) fn enum_names_of_file(file: u32) -> Vec<String> {
    (0..enum_count()).filter_map(enum_at).filter(|d| d.span.file == file).map(|d| d.name).collect()
}
