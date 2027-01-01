// SPDX-License-Identifier: MPL-2.0
//! Parser hooks of the error unions: `error` declarations, the type `E!T`,
//! `try` and the handlers of `catch`.

use super::{ErrSet, CATCH_NAME, REG, TRY_NAME, TY_PREFIX};
use crate::ast::{Expr, ExprKind, TypeExpr};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;
use crate::sema_match::{EnumDef, VariantDef};

/// One variant as written: name and payload types.
type Variant = (String, Vec<TypeExpr>);

impl<'a> Parser<'a> {
    /// `error FileError { NotFound(str), Denied }`
    fn errors_decl(&mut self) {
        let start = self.bump(); // 'error'
        let Some((name, nspan)) = self.ident("after 'error'") else {
            return self.errors_abort();
        };
        if !self.expect(TokKind::LBrace, "after the name of the error set") {
            return self.errors_abort();
        }
        let variants = self.errors_variants(&name);
        let end = self.span();
        self.close(TokKind::RBrace, "at the end of the error set");
        self.recovering = false;
        if variants.is_empty() {
            self.dg
                .error(nspan, format!("error set '{}' has no variant", name));
            return;
        }
        if !register_set(&name, Parser::join(start, end), variants) {
            self.dg
                .error(nspan, format!("error set '{}' is already declared", name));
        }
    }

    fn errors_abort(&mut self) {
        self.recovering = false;
        self.sync_item();
    }

    fn errors_variants(&mut self, set: &str) -> Vec<Variant> {
        let mut variants: Vec<Variant> = Vec::new();
        loop {
            while self.eat(&TokKind::Comma) {}
            if self.at(&TokKind::RBrace) || self.at_eof() {
                break;
            }
            let before = self.pos;
            let Some((vname, vspan)) = self.ident("for a variant of the error set") else {
                break;
            };
            let payload = self.errors_payload();
            if variants.iter().any(|v| v.0 == vname) {
                self.dg.error(
                    vspan,
                    format!(
                        "error variant '{}' is already declared in error set '{}'",
                        vname, set
                    ),
                );
            } else {
                variants.push((vname, payload));
            }
            if self.pos == before {
                self.bump();
            }
        }
        variants
    }

    /// `(T1, T2)` behind a variant name; empty without parentheses.
    fn errors_payload(&mut self) -> Vec<TypeExpr> {
        let mut types = Vec::new();
        if !self.eat(&TokKind::LParen) {
            return types;
        }
        while !self.at(&TokKind::RParen) && !self.at_eof() {
            match self.parse_type() {
                Some(t) => types.push(t),
                None => break,
            }
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        self.close(TokKind::RParen, "after the payload of a variant");
        types
    }

    /// What follows `catch` (and its binding): a block, a statement that
    /// leaves, or a value.
    fn errors_handler(&mut self) -> Expr {
        let leaves = matches!(
            self.kind(),
            TokKind::KwReturn | TokKind::KwBreak | TokKind::KwContinue
        );
        if leaves || self.at(&TokKind::LBrace) {
            let body = crate::matchexpr::arm_block(self, true);
            return crate::matchexpr::block_value(self, body);
        }
        self.or_expr()
    }
}

/// A set with data is also an enum of the same name, with the code as tag.
/// `false`: the name is taken.
fn register_set(name: &str, span: Span, variants: Vec<Variant>) -> bool {
    if super::is_error_set_name(name) {
        return false;
    }
    let has_data = variants.iter().any(|v| !v.1.is_empty());
    if has_data && !crate::sema_match::register_enum(enum_of(name, span, &variants)) {
        return false;
    }
    REG.with(|r| {
        let mut reg = r.borrow_mut();
        let i = reg.sets.len();
        reg.sets.push(ErrSet {
            name: name.to_string(),
            span,
            variants: variants.into_iter().map(|v| v.0).collect(),
            has_data,
            struct_idx: usize::MAX,
        });
        reg.by_name.insert(name.to_string(), i);
    });
    true
}

fn enum_of(name: &str, span: Span, variants: &[Variant]) -> EnumDef {
    let variants = variants
        .iter()
        .enumerate()
        .map(|(i, (vname, field_tys))| VariantDef {
            name: vname.clone(),
            tag: i as i128 + 1,
            field_tys: field_tys.clone(),
            fields: Vec::new(),
            offsets: Vec::new(),
        })
        .collect();
    EnumDef {
        name: name.to_string(),
        base: None,
        span,
        variants,
        struct_idx: usize::MAX,
        size: 0,
        align: 1,
        tag_slot: super::code_tag(),
    }
}

/// `// HOOK fehlerunionen` in `parser.rs::program` — `error` declaration.
pub(crate) fn hook_item(p: &mut Parser) -> bool {
    if matches!(p.kind(), TokKind::KwError) {
        p.errors_decl();
        return true;
    }
    false
}

/// `// HOOK fehlerunionen` in `parser.rs::parse_type_inner` — `E!T`.
/// The name is consumed already, `sp` is its position.
pub(crate) fn hook_type(p: &mut Parser, name: &str, sp: Span) -> Option<TypeExpr> {
    if !matches!(p.kind(), TokKind::Not) {
        return None;
    }
    p.bump();
    let inner = match unit_type(p) {
        Some(unit) => unit,
        None => p.parse_type()?,
    };
    let span = Parser::join(sp, inner.span());
    let idx = REG.with(|r| {
        let mut reg = r.borrow_mut();
        reg.pending.push((name.to_string(), sp, inner));
        reg.pending.len() - 1
    });
    Some(TypeExpr::Named(format!("{}{}", TY_PREFIX, idx), span))
}

/// `()` — only an error union may name "no value": `E!()`. It is carried as
/// the empty tuple until `hook_resolve_ty`.
fn unit_type(p: &mut Parser) -> Option<TypeExpr> {
    let next = p.toks.get(p.pos + 1).map(|t| t.kind.clone());
    if !p.at(&TokKind::LParen) || next != Some(TokKind::RParen) {
        return None;
    }
    let open = p.bump();
    let close = p.bump();
    Some(TypeExpr::Tuple(Vec::new(), Parser::join(open, close)))
}

/// ROUND 76 — THE PAYLOAD TYPE HAS TO BE VISIBLE TO THE MODULE RESOLVER TOO.
///
/// `hook_type` above does not leave the success type of `E!T` standing in
/// the syntax tree; it puts it aside into `pending` and leaves only the
/// placeholder `__eu#<n>` behind. That is what makes the two-phase
/// resolution work — but it also hides `T` from every pass that walks the
/// tree. `modules.rs::Resolver::ty` is exactly such a pass: it qualifies
/// every type name of a module with the module name, and it never saw the
/// ones inside an error union.
///
/// The consequence, found in round 76 while `lib/std/net.fi` was written:
/// a function of a MODULE could not return an error union over a struct of
/// its own module — `fn listen_tcp(..) -> NetError!Listener` reported
/// "unknown type 'Listener'", although the struct stood twenty lines above
/// it. In the root module the very same code worked, which is why the gap
/// survived seventy-five rounds: nothing outside a module had ever needed
/// it. `firnc1` never had the bug, because it renames while parsing —
/// there the payload is already qualified when it goes into `pending`.
///
/// These two functions hand the stored type expression out and take it
/// back. Out and back rather than a `&mut` on purpose: the resolver calls
/// itself while it works on the type, and a borrow held across that call
/// would be a second `borrow_mut` on the same `RefCell`.
pub(crate) fn pending_inner(name: &str) -> Option<(usize, TypeExpr)> {
    let idx: usize = name.strip_prefix(TY_PREFIX)?.parse().ok()?;
    let inner = REG.with(|r| r.borrow().pending.get(idx).map(|p| p.2.clone()))?;
    Some((idx, inner))
}

pub(crate) fn set_pending_inner(idx: usize, inner: TypeExpr) {
    REG.with(|r| {
        if let Some(p) = r.borrow_mut().pending.get_mut(idx) {
            p.2 = inner;
        }
    });
}

/// r733 — `fn f[T](x: T) -> AllocError!T`: when a template is instantiated the
/// payload of the placeholder `__eu#<n>` still names the type parameter.
/// This derives a NEW pending entry (same error set) whose payload is
/// `map(old payload)` and returns the new placeholder name. `None` when the
/// name is not a placeholder.
pub(crate) fn pending_derive<F: FnOnce(&TypeExpr) -> TypeExpr>(
    name: &str,
    map: F,
) -> Option<String> {
    let idx: usize = name.strip_prefix(TY_PREFIX)?.parse().ok()?;
    let (set, sp, inner) = REG.with(|r| r.borrow().pending.get(idx).cloned())?;
    let new_inner = map(&inner);
    let n = REG.with(|r| {
        let mut reg = r.borrow_mut();
        reg.pending.push((set, sp, new_inner));
        reg.pending.len() - 1
    });
    Some(format!("{}{}", TY_PREFIX, n))
}

/// `// HOOK fehlerunionen` in `parser.rs::primary` — `try expression`.
pub(crate) fn hook_primary(p: &mut Parser) -> Option<Expr> {
    if !matches!(p.kind(), TokKind::KwTry) {
        return None;
    }
    let start = p.bump();
    let inner = crate::parse_checked::route_checked(p.unary());
    let span = Parser::join(start, inner.span);
    Some(p.mk(span, ExprKind::Call(TRY_NAME.to_string(), vec![inner], span)))
}

/// `// HOOK fehlerunionen` in `parser.rs::expr` — `expression catch handler`.
/// Binds weaker than every operator and is left associative.
pub(crate) fn hook_catch(p: &mut Parser, mut lhs: Expr) -> Expr {
    while matches!(p.kind(), TokKind::KwCatch) {
        p.bump();
        // `catch |e| …` binds the error value to `e`
        let mut bind: Option<String> = None;
        if p.eat(&TokKind::Pipe) {
            match p.ident("after '|' in 'catch |e|'") {
                Some((n, _)) => bind = Some(n),
                None => return lhs,
            }
            if !p.expect(TokKind::Pipe, "after the name of the error binding") {
                return lhs;
            }
        }
        let rhs = p.errors_handler();
        let span = Parser::join(lhs.span, rhs.span);
        let subject = crate::parse_checked::route_checked(lhs);
        let e = p.mk(span, ExprKind::Call(CATCH_NAME.to_string(), vec![subject, rhs], span));
        if let Some(n) = bind {
            REG.with(|r| r.borrow_mut().catch_bind.insert(e.id, n));
        }
        lhs = e;
    }
    lhs
}
