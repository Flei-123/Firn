// SPDX-License-Identifier: MPL-2.0
//! `impl Box[T] { .. }` and `impl Show for Box[T] { .. }`: the methods become templates of the
//! generic type and are expanded with each of its instances.

use crate::ast::{FnDecl, TypeExpr};
use crate::diag::Span;
use crate::fx::HashSet;
use crate::impls;
use crate::lexer::TokKind;
use crate::parser::Parser;
use crate::sema_generic::{self, FnTemplate, TyParam};

/// The head of the block being read.
struct Block<'a> {
    base: &'a str,
    self_ty: String,
    span: Span,
    params: Vec<TyParam>,
    iface: Option<String>,
}

pub(crate) fn hook_item(p: &mut Parser) -> bool {
    let is_for = matches!(p.toks.get(p.pos + 2).map(|t| &t.kind), Some(TokKind::KwFor));
    let base_at = if is_for { 3 } else { 1 };
    let base = match p.toks.get(p.pos + base_at).map(|t| &t.kind) {
        Some(TokKind::Ident(n)) => n.clone(),
        _ => return false,
    };
    if !sema_generic::is_generic_struct(&base) {
        return false;
    }
    impl_decl(p, &base, is_for);
    true
}

fn impl_decl(p: &mut Parser, base: &str, is_for: bool) {
    p.bump();
    if !p.pending_attrs.is_empty() {
        let sp = p.pending_attrs[0].span;
        p.dg.error_note(
            sp,
            "no attribute is allowed before 'impl'".to_string(),
            "write the attribute before the individual method".to_string(),
        );
        p.pending_attrs.clear();
    }
    let mut iface = None;
    if is_for {
        let Some((name, _)) = p.ident("after 'impl'") else { return abort(p) };
        p.bump(); // 'for'
        iface = Some(name);
    }
    let Some((_, tsp)) = p.ident("after 'impl'") else { return abort(p) };
    let Some(mut params) = p.generic_params() else { return abort(p) };
    p.where_params(&mut params, "impl block");
    let args: Vec<TypeExpr> = params.iter().map(|t| TypeExpr::Named(t.name.clone(), tsp)).collect();
    sema_generic::enter_template();
    let self_ty = p.note_inst(base, args, tsp, false);
    if !p.expect(TokKind::LBrace, "after the type name in 'impl'") {
        sema_generic::leave_template();
        return abort(p);
    }
    let block = Block { base, self_ty, span: tsp, params, iface };
    let ok = body(p, &block);
    sema_generic::leave_template();
    if !ok {
        return abort(p);
    }
    p.close(TokKind::RBrace, "at the end of the impl block");
    p.recovering = false;
}

fn abort(p: &mut Parser) {
    p.recovering = false;
    p.sync_item();
}

fn body(p: &mut Parser, block: &Block) -> bool {
    crate::assoc::set_impl_ty(block.iface.as_ref().map(|_| block.self_ty.as_str()));
    let mut defined: HashSet<String> = Default::default();
    let ok = items(p, block, &mut defined);
    crate::assoc::set_impl_ty(None);
    if let (true, Some(iface)) = (ok, &block.iface) {
        finish_impl(p, block, iface, &defined);
    }
    ok
}

/// The block is complete once it is read: no instance is needed to see a missing method.
fn finish_impl(p: &mut Parser, block: &Block, iface: &str, defined: &HashSet<String>) {
    let methods = crate::iface::method_names(iface);
    for (method, has_default) in &methods {
        if !has_default && !defined.contains(&impls::fn_name(block.base, method)) {
            p.dg.error(block.span, format!("'{}' does not implement the method '{}.{}'", block.base, iface, method));
        }
    }
    let names = methods.into_iter().map(|m| m.0).collect();
    if !crate::iface_instances::remember(iface, block.base, &block.params, names, block.span) {
        p.dg.error(block.span, format!("'{}' already implements the interface '{}'", block.base, iface));
    }
    crate::iface_default::add_generic_defaults(p, iface, block.base, &block.self_ty, &block.params, defined);
}

fn items(p: &mut Parser, block: &Block, defined: &mut HashSet<String>) -> bool {
    loop {
        while p.eat(&TokKind::Semi) {}
        if p.at(&TokKind::RBrace) || p.at_eof() || p.dg.is_full() {
            return true;
        }
        let before = p.pos;
        if let (true, Some(iface)) = (crate::assoc::at_type_item(p), &block.iface) {
            let names: Vec<String> = block.params.iter().map(|t| t.name.clone()).collect();
            if !crate::assoc::generic_impl_item(p, iface, block.base, names) {
                return false;
            }
            continue;
        }
        if !p.at(&TokKind::KwFn) && !p.at_unsafe_fn() && !crate::privacy::at_priv(p) {
            p.error_here(format!("expected 'fn' in an impl block, found '{}'", p.kind().text()));
            return false;
        }
        let Some((decl, own)) = impls::method(p, block.base, &block.self_ty, block.span, block.iface.is_some()) else {
            return false;
        };
        defined.insert(decl.name.clone());
        if own.is_empty() && !sema_generic::made_on_call(block.base, &method_of(block.base, &decl), &decl) {
            register(p, block.base, &block.params, decl);
        } else {
            crate::generic_method::register(p, block.base, block.params.to_vec(), own, decl);
        }
        if p.pos == before {
            p.bump();
        }
    }
}

fn method_of(base: &str, decl: &FnDecl) -> String {
    decl.name[base.len() + impls::SEP.len()..].to_string()
}

pub(crate) fn register(p: &mut Parser, base: &str, params: &[TyParam], decl: FnDecl) {
    let method = method_of(base, &decl);
    let key = decl.name.clone();
    let span = decl.span;
    let tpl = FnTemplate { params: params.to_vec(), decl };
    if !sema_generic::add_method_template(base, &method, key, tpl) {
        p.dg.error(
            span,
            format!("method '{}' of '{}' is already declared", method, base),
        );
    }
}
