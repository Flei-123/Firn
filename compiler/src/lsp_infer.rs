// SPDX-License-Identifier: MPL-2.0
//! The type of a value at the cursor, read from declarations and initializers.
//! Deliberately not the type checker: while `v.` is being typed the file does
//! not compile, and a wrong guess only costs a completion list.

use std::path::PathBuf;

use crate::ast::{BinOp, Block, ExprKind, FnDecl, Program, Stmt, TypeExpr};
use crate::ast::Expr;
use crate::diag::Diags;
use crate::lsp_members::{members, MemberItem};

/// Initializers can name each other; this bounds the walk.
const MAX_DEPTH: u32 = 8;

pub struct Context<'a> {
    pub doc_path: &'a str,
    pub modules: &'a [PathBuf],
    pub aliases: &'a [String],
    /// The document with the line under the cursor blanked, so that it parses.
    pub src: String,
    pub line: u32,
    prog: Program,
}

impl<'a> Context<'a> {
    /// `line0` is the 0-based line under the cursor.
    pub fn new(doc_path: &'a str, src: &str, modules: &'a [PathBuf], aliases: &'a [String], line0: u32) -> Self {
        let blanked: Vec<&str> =
            src.lines().enumerate().map(|(i, l)| if i as u32 == line0 { "" } else { l }).collect();
        let src = blanked.join("\n") + "\n";
        let mut dg = Diags::new(doc_path, &src);
        let prog = crate::lsp_parse::parse_file(doc_path, &src, &mut dg);
        Context { doc_path, modules, aliases, src, line: line0 + 1, prog }
    }

    pub fn members(&self, ty: &str) -> Vec<MemberItem> {
        members(self.doc_path, &self.src, self.modules, ty)
    }

    /// Type of `a.b.c`.
    pub fn type_of_chain(&self, chain: &[String]) -> Option<String> {
        let (first, fields) = chain.split_first()?;
        let mut ty = if first.starts_with('"') { "str".to_string() } else { self.variable(first, 0)? };
        for field in fields {
            ty = self.field_type(&ty, field)?;
        }
        Some(ty)
    }

    fn field_type(&self, ty: &str, field: &str) -> Option<String> {
        let found = self.members(ty).into_iter().find(|m| m.is_field && m.name == field)?;
        self.head_of_text(found.signature.split_once(':')?.1)
    }

    /// `*mut Vec[str]` -> `Vec`, `geo.Pt` -> `Pt`.
    fn head_of_text(&self, text: &str) -> Option<String> {
        let mut t = text.trim();
        while let Some(rest) = t.strip_prefix(['*', '&']) {
            t = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
        }
        let base = t.split(['[', ' ', ',']).next()?;
        let base = base.rsplit('.').next()?;
        (!base.is_empty()).then(|| base.to_string())
    }

    /// The parser folds generic arguments and module names into one name.
    fn head_of_name(&self, name: &str) -> String {
        let mut parts = name.split("__").flat_map(|p| p.split('.'));
        let first = parts.next().unwrap_or(name);
        if self.aliases.iter().any(|a| a == first) {
            return parts.next().unwrap_or(first).to_string();
        }
        first.split('[').next().unwrap_or(first).to_string()
    }

    fn head(&self, ty: &TypeExpr) -> Option<String> {
        match ty {
            TypeExpr::Named(n, _) => Some(self.head_of_name(n)),
            TypeExpr::Ptr { inner, .. } => self.head(inner),
            _ => None,
        }
    }

    /// The function or method whose body holds the cursor line.
    fn enclosing(&self) -> Option<&FnDecl> {
        self.prog.funcs.iter().filter(|f| f.span.file == 0 && f.span.line <= self.line).max_by_key(|f| f.span.line)
    }

    fn variable(&self, name: &str, depth: u32) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        if let Some(f) = self.enclosing() {
            if let Some((ty, init)) = last_binding(&f.body, name, self.line) {
                return match ty {
                    Some(t) => self.head(t),
                    None => self.expression(init, depth + 1),
                };
            }
            if let Some(p) = f.params.iter().find(|p| p.name == name) {
                return self.head(&p.ty);
            }
        }
        let constant = self.prog.consts.iter().find(|c| c.name == name)?;
        self.expression(&constant.value, depth + 1)
    }

    fn expression(&self, e: &Expr, depth: u32) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        match &e.kind {
            ExprKind::Text(..) => Some("str".to_string()),
            ExprKind::Int(_) => Some("i64".to_string()),
            ExprKind::Float(..) => Some("f64".to_string()),
            ExprKind::FloatF32(_) => Some("f32".to_string()),
            ExprKind::Bool(_) => Some("bool".to_string()),
            ExprKind::Ident(n) => self.variable(n, depth + 1),
            ExprKind::StructLit(n, ..) => Some(self.head_of_name(n)),
            ExprKind::Cast(_, t) => self.head(t),
            ExprKind::Unary(_, inner) => self.expression(inner, depth + 1),
            ExprKind::Binary(op, _, _) if op.is_cmp() || matches!(op, BinOp::LAnd | BinOp::LOr) => {
                Some("bool".to_string())
            }
            ExprKind::Binary(_, left, _) => self.expression(left, depth + 1),
            ExprKind::IfElse(_, then, _) => self.expression(then, depth + 1),
            ExprKind::Field(base, field, _) => self.field_type(&self.expression(base, depth + 1)?, field),
            ExprKind::Call(name, args, _) => self.call(name, args, depth),
            _ => None,
        }
    }

    /// The result type of a call, from the callee's header.
    fn call(&self, name: &str, args: &[Expr], depth: u32) -> Option<String> {
        if let Some(method) = crate::impls::method_name(name) {
            let receiver = self.expression(args.first()?, depth + 1)?;
            let found = self.members(&receiver).into_iter().find(|m| !m.is_field && m.name == method)?;
            return self.head_of_text(found.signature.split_once("->")?.1);
        }
        if name.starts_with("vec_new") || name.starts_with("Vec__new") {
            return Some("Vec".to_string());
        }
        let f = self.prog.funcs.iter().find(|f| f.name == name)?;
        self.head(f.ret.as_ref()?)
    }
}

/// The last `let`/`var` of `name` in the block that starts before `line`.
fn last_binding<'a>(block: &'a Block, name: &str, line: u32) -> Option<(Option<&'a TypeExpr>, &'a Expr)> {
    let mut found = None;
    for s in &block.stmts {
        walk(s, name, line, &mut found);
    }
    found
}

fn walk<'a>(s: &'a Stmt, name: &str, line: u32, found: &mut Option<(Option<&'a TypeExpr>, &'a Expr)>) {
    let nested = |b: &'a Block, found: &mut Option<(Option<&'a TypeExpr>, &'a Expr)>| {
        for s in &b.stmts {
            walk(s, name, line, found);
        }
    };
    match s {
        Stmt::Let { name: n, ty, init, span, .. } if n == name && span.line < line => *found = Some((ty.as_ref(), init)),
        Stmt::If { then, els, .. } => {
            nested(then, found);
            if let Some(e) = els {
                walk(e, name, line, found);
            }
        }
        Stmt::For { body, .. } | Stmt::While { body, .. } => nested(body, found),
        Stmt::Block(b) => nested(b, found),
        Stmt::Defer(inner, _, _) => walk(inner, name, line, found),
        _ => {}
    }
}

#[cfg(test)]
mod scratch_probe {
    #[test]
    fn scratch() {
        let src = "fn main() {\n    var v = Vec[i64].new()\n}\n";
        std::fs::write("/tmp/l1probe.fi", src).unwrap();
        let mut dg = crate::diag::Diags::new("/tmp/l1probe.fi", src);
        let p = crate::lsp_parse::parse_file("/tmp/l1probe.fi", src, &mut dg);
        println!("STMT {} {:?}", dg.has_errors(), p.funcs[0].body.stmts.first().map(|s| format!("{:?}", s).chars().take(400).collect::<String>()));
        std::fs::remove_file("/tmp/l1probe.fi").unwrap();
    }
}
