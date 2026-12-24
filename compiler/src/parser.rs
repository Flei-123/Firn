// SPDX-License-Identifier: MPL-2.0
//! Hand-written, recursive descent parser (no generator).
//!
//! INTERFACE (fixed):
//!   `pub fn parse(toks: &[Token], dg: &mut Diags) -> ast::Program`
//! The parser hands out consecutive `ExprId`s from 0 upwards and sets
//! `Program::expr_count`. It MUST recover after an error at statement or
//! item level and report further errors.
//!
//! Grammar: SPEC §10.1. Precedence (weak -> strong):
//!   `||` , `&&` , comparison (not associative) , `+ - | ^` , `* / % & << >>` ,
//!   unary `- ! & *` , postfix `. [] () as`.
//! The semicolon is optional: a line break ends a statement.

use crate::ast::{
    Attr, Block, ConstDecl, Expr, ExprKind, BinOp, ExternInfo, FnDecl, ImportDecl, Param, Program, Stmt,
    StructDecl, TypeExpr, UnOp,
};
use crate::fx::HashSet;
use crate::diag::{Diags, Span};
use crate::lexer::{TokKind, Token};

/// Maximum nesting depth (expressions, blocks, types). Beyond it there is a
/// clean error rather than a stack overflow.
const MAX_DEPTH: u32 = 200;

pub(crate) struct Parser<'a> {
    pub(crate) toks: &'a [Token],
    pub(crate) pos: usize,
    pub(crate) dg: &'a mut Diags,
    pub(crate) next_id: u32,
    pub(crate) depth: u32,
    /// An error has already been reported in the current statement.
    pub(crate) recovering: bool,
    /// `ident {` is NO struct literal in conditions but a name + block.
    pub(crate) no_struct_lit: bool,
    /// Bracket depth: inside `(...)`, `[...]`, `{...}` of an expression the
    /// expression may run across lines, outside it may not.
    pub(crate) paren_depth: u32,
    /// Number of the source file (module system, `modules.rs`).
    pub(crate) file: u32,
    /// Known module names from `import`: only with those is `alias.item` a
    /// qualified name and not a field access.
    pub(crate) modules: HashSet<String>,
    /// Nesting depth of the loops — `break`/`continue` need it.
    pub(crate) loop_depth: u32,
    /// Attributes that stood immediately in front of the next declaration
    /// (`attrs.rs`). Taken over by `fn_decl`/`struct_decl`.
    pub(crate) pending_attrs: Vec<crate::ast::Attr>,
    /// Hidden `var _fseg<N>` of the string interpolation (round 39): they get
    /// hoisted AHEAD of the next statement (`block` empties the list).
    pub(crate) hoist: Vec<Stmt>,
    /// **Round TUPLES** -- statements that stand right AFTER the statement
    /// being parsed (`block` appends them): the bindings of
    /// `let (a, b) = f()`.
    pub(crate) after: Vec<Stmt>,
    /// **Round TUPLES** -- how many hidden tuple bindings this file has made
    /// (`__tup#<k>#<n>`); `lib/firnc1/parser.fi` counts the same way, so the
    /// two syntax trees carry the same names.
    pub(crate) tup_seq: u32,
    /// local functions of the blocks being parsed (localfn.rs)
    pub(crate) local_fns: crate::localfn::LocalFns,
    /// parameters written as patterns, bound at the start of the body
    pub(crate) param_pats: Vec<crate::tuple_sugar::ParamPattern>,
    /// r725 -- `e?` on an Option: hidden `let __q#L_C = e` + early `return opt_none[U]()`
    /// statements, hoisted in front of the statement that contains the `?`.
    pub(crate) qpend: Vec<(String, Expr, Option<Expr>)>,
    /// r725 -- prelude of the statement just parsed (`block` drains it BEFORE the statement).
    pub(crate) pre: Vec<Stmt>,
    /// r725 -- > 0: a `?` here would run unconditionally although the source says
    /// conditionally (right side of `&&`/`||`, lambda expression, `while` condition).
    pub(crate) no_q: u32,
    /// r725 -- > 0: inside a statement (a `?` needs one to hoist in front of).
    pub(crate) stmt_depth: u32,
    pub(crate) arm_depth: u32,
    /// r725 -- declared result type of the function being parsed (None: no/unknown).
    pub(crate) cur_ret: Option<TypeExpr>,
    /// > 0: an interpolation is already running — nesting does not exist yet.
    pub(crate) interp_depth: u32,
    /// **ROUND 79** — `[T; _]` is only allowed where an initializer follows
    /// that the length can be taken from: the type of a `let`/`var`.
    /// `let_stmt` switches it on around exactly that call; everywhere else a
    /// `_` is refused in the parser, so `ast::LEN_INFER` never leaves it.
    pub(crate) infer_len_ok: bool,
    /// **ROUND REF** -- `fn_decl` allows the parameter spellings `&T` and
    /// `inout T` while it parses its list (`refparam.rs`).
    pub(crate) allow_ref_params: bool,
    pub(crate) ref_params: Vec<crate::refparam::RefParam>,
    /// **r664** -- `fn_decl` allows `x: T = <const-expr>` while it parses
    /// the parameter list of a plain function (`dargs/`).
    pub(crate) allow_defaults: bool,
    /// wf-py -- innermost statement of the comprehension being parsed (`collsugar.rs`).
    pub(crate) comp_leaf: Option<crate::collsugar::CollLeaf>,
    /// wf-py -- the `for (a, b) in ..` being built is a comprehension clause.
    pub(crate) comp_for_pair: bool,
}

/// **Round TUPLES** -- the pattern of `let (a, b) = ..`.
#[derive(Clone)]
pub(crate) enum TuplePat {
    Name(String, Span),
    Skip,
    Tuple(Vec<TuplePat>, Span),
}

fn starts_stmt(k: &TokKind) -> bool {
    matches!(
        k,
        TokKind::KwLet
            | TokKind::KwVar
            | TokKind::KwIf
            | TokKind::KwWhile
            | TokKind::KwReturn
            | TokKind::KwFn
            | TokKind::KwStruct
            | TokKind::KwConst
            | TokKind::KwFor
            | TokKind::KwBreak
            | TokKind::KwContinue
            | TokKind::KwDefer
            | TokKind::KwErrDefer
            | TokKind::KwMatch
    )
}

/// **ROUND 68** — the tokens that carry an expression over a line break.
/// Every one of them is INFIX ONLY: no statement of the language may begin
/// with it, so the reading is unambiguous. See `Parser::cont`.
fn continues_line(k: &TokKind) -> bool {
    matches!(
        k,
        TokKind::Plus
            | TokKind::Minus
            | TokKind::Slash
            | TokKind::Percent
            | TokKind::Amp
            | TokKind::Pipe
            | TokKind::Caret
            | TokKind::Shl
            | TokKind::Shr
            | TokKind::AndAnd
            | TokKind::OrOr
            | TokKind::QuestionQuestion
            | TokKind::EqEq
            | TokKind::NotEq
            | TokKind::Lt
            | TokKind::Le
            | TokKind::Gt
            | TokKind::Ge
            | TokKind::Dot
            | TokKind::KwAs
    )
}

fn starts_item(k: &TokKind) -> bool {
    matches!(
        k,
        TokKind::KwFn
            | TokKind::KwStruct
            | TokKind::KwConst
            | TokKind::KwProfile
            | TokKind::KwExtern
            | TokKind::KwImport
            | TokKind::KwExport
            | TokKind::KwEnum
            | TokKind::KwError
    )
}

/// r738: method names of the slice sugar (`x[a:b:c]`, `x[a:b] = e`).
pub(crate) const SLICE_STEP: &str = "slice_step";
pub(crate) const SLICE_ASSIGN: &str = "slice_assign";

impl<'a> Parser<'a> {
    // -------------------------------------------------------------------- Basics

    pub(crate) fn kind(&self) -> &TokKind {
        // The stream always ends with Eof; the index is never raised beyond it.
        match self.toks.get(self.pos) {
            Some(t) => &t.kind,
            None => &TokKind::Eof,
        }
    }

    pub(crate) fn span(&self) -> Span {
        match self.toks.get(self.pos) {
            Some(t) => t.span,
            None => match self.toks.last() {
                Some(t) => t.span,
                None => Span::in_file(self.file, 1, 1, 1),
            },
        }
    }

    pub(crate) fn at(&self, k: &TokKind) -> bool {
        self.kind() == k
    }

    pub(crate) fn at_eof(&self) -> bool {
        matches!(self.kind(), TokKind::Eof)
    }

    /// Does the current token stand first on its line?
    fn at_line_start(&self) -> bool {
        if self.pos == 0 {
            return true;
        }
        match (self.toks.get(self.pos), self.toks.get(self.pos - 1)) {
            (Some(cur), Some(prev)) => cur.span.line > prev.span.line,
            _ => true,
        }
    }

    /// May the expression be continued with the current token?
    ///
    /// Outside brackets a line break closes the statement (SPEC §10:
    /// semicolon optional). **ROUND 68** adds the LINE CONTINUATION: a token
    /// that can only ever CONTINUE an expression — a binary operator, the
    /// dot of a field access, the `as` of a conversion — carries the
    /// expression across the line break, so a long condition or a long mask
    /// may be broken with the operator at the START of the following line.
    ///
    /// `*`, `(` and `[` are deliberately NOT in that set, and that is the
    /// whole point of the list: a line may legitimately begin with
    /// `*p = 0`, with `(*p).f = 0` or with an index, and none of those may
    /// silently become a multiplication, a call or an index belonging to
    /// the line before (`tests/1233_no_continuation.fi`).
    pub(crate) fn cont(&self) -> bool {
        self.paren_depth > 0 || !self.at_line_start() || continues_line(self.kind()) || crate::coalesce::at_chain(self)
    }

    pub(crate) fn bump(&mut self) -> Span {
        let s = self.span();
        if !self.at_eof() {
            self.pos += 1;
        }
        s
    }

    pub(crate) fn eat(&mut self, k: &TokKind) -> bool {
        if self.at(k) {
            self.bump();
            true
        } else {
            false
        }
    }

    pub(crate) fn error_here(&mut self, msg: impl Into<String>) {
        let sp = self.span();
        self.dg.error(sp, msg);
        self.recovering = true;
    }

    /// Expects a particular token; otherwise the error sits at the OFFENDER.
    pub(crate) fn expect(&mut self, k: TokKind, ctx: &str) -> bool {
        if self.eat(&k) {
            return true;
        }
        if !self.recovering {
            self.error_here(format!(
                "expected '{}' {}, found '{}'",
                k.text(),
                ctx,
                self.kind().text()
            ));
        }
        false
    }

    /// Like `expect`, but reports nothing when the statement is broken already.
    pub(crate) fn close(&mut self, k: TokKind, ctx: &str) -> bool {
        if self.eat(&k) {
            return true;
        }
        if self.recovering {
            return false;
        }
        self.error_here(format!(
            "expected '{}' {}, found '{}'",
            k.text(),
            ctx,
            self.kind().text()
        ));
        false
    }

    pub(crate) fn ident(&mut self, ctx: &str) -> Option<(String, Span)> {
        if let TokKind::Ident(name) = self.kind() {
            let name = name.clone();
            let sp = self.bump();
            return Some((name, sp));
        }
        if !self.recovering {
            self.error_here(format!(
                "expected a name {}, found '{}'",
                ctx,
                self.kind().text()
            ));
        }
        None
    }

    /// Qualified name `module.name`: only when `module` is known through
    /// `import` is the dot read as a module access — otherwise it stays a
    /// field access. The name is passed on as "module.name";
    /// `modules.rs` resolves it while merging.
    pub(crate) fn qualify(&mut self, name: String, sp: Span) -> (String, Span) {
        if !self.modules.contains(&name) || !self.at(&TokKind::Dot) {
            return (name, sp);
        }
        let member = match self.toks.get(self.pos + 1).map(|t| t.kind.clone()) {
            Some(TokKind::Ident(m)) => m,
            _ => return (name, sp),
        };
        self.bump(); // '.'
        let msp = self.bump(); // label
        (format!("{}.{}", name, member), Parser::join(sp, msp))
    }

    pub(crate) fn mk(&mut self, span: Span, kind: ExprKind) -> Expr {
        let id = self.next_id;
        self.next_id += 1;
        Expr { id, span, kind }
    }

    /// Placeholder for a broken expression (the error has already been reported).
    pub(crate) fn broken_expr(&mut self, span: Span) -> Expr {
        self.mk(span, ExprKind::Int(0))
    }

    /// One span over both. **ROUND 79** — `Span::in_file` and no longer
    /// `Span::new`: the latter sets the file number to 0, so every joined
    /// span of a MODULE pointed into the root file. Nothing noticed for a
    /// long time because the joined spans (statements, blocks) were used by
    /// no message that a module can produce; the escape analysis of this
    /// round is the first one, and it showed a `return` of `lib/gc/gc.fi`
    /// under a line number of the test file.
    pub(crate) fn join(a: Span, b: Span) -> Span {
        // ROUND 72 FOUND THIS: `Span::new` always sets `file: 0` (the doc
        // comment on it says as much -- `Span::in_file` is the one that
        // takes a real file number, `diag.rs`). `a`/`b` are on the same
        // line here BY DEFINITION (the condition below requires it), which
        // for a module-system program means the same FILE too -- but
        // building the joined span with `Span::new` silently threw `a`'s
        // own `file` away and replaced it with 0 regardless, so every
        // compound expression (`a op b`, a call, anything `join` merges)
        // inside an IMPORTED file reported itself as living in the ROOT
        // file at whatever line/column happened to share this span's
        // shape. Nothing printed that number to a human before this round
        // -- `firnc0`'s own compile-time diagnostics apparently never hit
        // this exact path with a genuinely multi-file span, or always hit
        // the `else` branch instead; a CHECKED PANIC MESSAGE (SPEC section
        // 13, `L9`) is the first thing that put `span.file` in front of a
        // user for a RUNTIME event, and it printed the wrong file the
        // first time it had more than one to choose from (found running
        // `tests/1180_layout_position.fi`, a multi-module program).
        if a.line == b.line && b.col + b.len > a.col {
            Span::in_file(a.file, a.line, a.col, b.col + b.len - a.col)
        } else {
            a
        }
    }

    pub(crate) fn too_deep(&mut self) -> bool {
        if self.depth < MAX_DEPTH {
            return false;
        }
        if !self.recovering {
            self.error_here(format!(
                "nested too deeply (more than {} levels)",
                MAX_DEPTH
            ));
        }
        // Force progress, so that no endless loop arises.
        self.bump();
        true
    }

    // ---------------------------------------------------------------- Error recovery

    /// Advance to the end of the statement: swallow ';', stop in front of '}'
    /// or of a statement keyword at the start of a line.
    fn sync_stmt(&mut self) {
        loop {
            match self.kind() {
                TokKind::Eof | TokKind::RBrace => return,
                TokKind::Semi => {
                    self.bump();
                    return;
                }
                k if starts_stmt(k) && self.at_line_start() => return,
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// Advance to the next item at top level.
    pub(crate) fn sync_item(&mut self) {
        while !self.at_eof() && !starts_item(self.kind()) {
            self.bump();
        }
    }

    // ------------------------------------------------------------------ Types

    /// See `not_implemented_ty` at the end of the file.
    pub(crate) fn parse_type(&mut self) -> Option<TypeExpr> {
        if self.too_deep() {
            return None;
        }
        self.depth += 1;
        let t = self.parse_type_inner();
        self.depth -= 1;
        t
    }

    fn parse_type_inner(&mut self) -> Option<TypeExpr> {
        match self.kind().clone() {
            // ROUND 58 — `fn(T1, T2) -> R`, the type of a function VALUE.
            // Unambiguous: in a type position the keyword `fn` can mean
            // nothing else, and a declaration always carries a name after it.
            TokKind::KwFn => {
                let start = self.bump();
                if !self.expect(TokKind::LParen, "after 'fn' in a function type") {
                    return None;
                }
                let mut params = Vec::new();
                if !self.at(&TokKind::RParen) {
                    loop {
                        params.push(self.parse_type()?);
                        if self.eat(&TokKind::Comma) {
                            if self.at(&TokKind::RParen) {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                }
                let mut end = self.span();
                if !self.expect(TokKind::RParen, "after the parameters of a function type") {
                    return None;
                }
                let mut ret = None;
                if self.at(&TokKind::Arrow) {
                    self.bump();
                    let r = self.parse_type()?;
                    end = r.span();
                    ret = Some(Box::new(r));
                }
                Some(TypeExpr::Fn { params, ret, span: Parser::join(start, end) })
            }
            // ROUND TUPLES -- `(T1, T2, ..)`: at least two elements.
            TokKind::LParen => {
                let start = self.bump();
                let mut elems = Vec::new();
                loop {
                    if self.at(&TokKind::RParen) {
                        break;
                    }
                    elems.push(self.parse_type()?);
                    if self.eat(&TokKind::Comma) {
                        continue;
                    }
                    break;
                }
                let end = self.span();
                if !self.expect(TokKind::RParen, "after the element types of a tuple type") {
                    return None;
                }
                let span = Parser::join(start, end);
                if elems.len() < 2 {
                    self.dg.error_note(
                        span,
                        "a tuple type has at least two elements",
                        "write `(T1, T2)`; a single type needs no parentheses",
                    );
                    self.recovering = true;
                    return None;
                }
                Some(TypeExpr::Tuple(elems, span))
            }
            TokKind::Star => {
                let start = self.bump();
                let mutable = self.eat(&TokKind::KwMut);
                let inner = self.parse_type()?;
                let span = Parser::join(start, inner.span());
                Some(TypeExpr::Ptr { mutable, inner: Box::new(inner), span })
            }
            TokKind::LBracket => {
                let start = self.bump();
                let elem = self.parse_type()?;
                if !self.expect(TokKind::Semi, "after the element type of an array type") {
                    return None;
                }
                let len = match self.kind().clone() {
                    TokKind::Int(v) if v >= 0 => {
                        self.bump();
                        v as u64
                    }
                    // ROUND 79 (gap 10 of docs/ROUND66.md): `[u8; _]` — the
                    // length comes out of the initializer. `let_stmt` fills
                    // it in as soon as it has read the initializer, so
                    // `LEN_INFER` never reaches the type checker.
                    TokKind::Ident(n) if n == "_" => {
                        let sp = self.span();
                        self.bump();
                        if !self.infer_len_ok {
                            self.dg.error_note(
                                sp,
                                "the length '_' needs an initializer to be taken from",
                                "it works in a 'let'/'var' with a literal; a parameter, a field and a 'const' have to write the number out",
                            );
                            // No follow-up message for the same construct:
                            // `expected ')' after the parameter list` would
                            // say nothing the line above does not.
                            self.recovering = true;
                            return None;
                        }
                        crate::ast::LEN_INFER
                    }
                    // r679: constants and operators (`arraylen.rs`)
                    _ => {
                        let e = self.expr();
                        match crate::arraylen::eval(self.file, &e) {
                            Ok(v) => v,
                            // go on to the `]`, or it is reported a second time
                            Err(msg) => {
                                self.dg.error(e.span, format!("expected an integer array length: {}", msg));
                                0
                            }
                        }
                    }
                };
                let end = self.span();
                if !self.expect(TokKind::RBracket, "after the array length") {
                    return None;
                }
                Some(TypeExpr::Array {
                    elem: Box::new(elem),
                    len,
                    span: Parser::join(start, end),
                })
            }
            TokKind::Ident(name) => {
                let sp = self.bump();
                if let Some(t) = crate::assoc::hook_type(self, &name, sp) {
                    return Some(t);
                }
                // Integration: type constructors that the SPEC describes but
                // stage 0 does NOT implement report a clear error here instead
                // of a clueless syntax error (SPEC §14 "not contained").
                // HOOK gc: `Gc[C]` and `GcWeak[C]` (gc.rs)
                if let Some(t) = crate::gc::hook_type(self, &name, sp) {
                    return Some(t);
                }
                // HOOK iface: `dyn I` — the interface value (iface.rs)
                if let Some(t) = crate::iface::hook_type(self, &name, sp) {
                    return Some(t);
                }
                // HOOK alias: `type X = T` -- a use is replaced by the target
                // (alias.rs). A qualified `m.X` is the renamer's job
                // (modules.rs): the dot has not been read yet, so a name
                // followed by `.` is left alone here.
                if !self.at(&TokKind::Dot) || !self.modules.contains(&name) {
                    match crate::alias::hook_use(self, &name, sp) {
                        crate::alias::Use::Expanded(t) => return Some(t),
                        crate::alias::Use::Failed => return None,
                        crate::alias::Use::NotAlias => {}
                    }
                }
                if self.kind() == &TokKind::LBracket
                    && !crate::sema_generic::is_generic_struct(&name)
                {
                    if let Some(basic) = not_implemented_ty(&name) {
                        self.dg.error_note(
                            sp,
                            format!("'{}[T]' is not implemented in stage 0", name),
                            basic,
                        );
                        self.recovering = true;
                        return None;
                    }
                }
                // HOOK fehlerunionen: error union `E!T` (errors.rs)
                if let Some(t) = crate::errors::hook_type(self, &name, sp) {
                    return Some(t);
                }
                // HOOK types: qualified generic type `mod.Vec[i32]` (r707)
                if let Some(t) = crate::sema_generic::hook_qual_generic_type(self, &name, sp) {
                    return Some(t);
                }
                // HOOK types: generic type `Vec[i32]` (sema_generic.rs)
                if let Some(t) = crate::sema_generic::hook_generic_type(self, &name, sp) {
                    return Some(t);
                }
                let (name, sp) = self.qualify(name, sp);
                Some(TypeExpr::Named(name, sp))
            }
            other => {
                if !self.recovering {
                    self.error_here(format!("expected a type, found '{}'", other.text()));
                }
                None
            }
        }
    }

    // ------------------------------------------------------------ Expressions

    pub(crate) fn expr(&mut self) -> Expr {
        if self.too_deep() {
            let sp = self.span();
            return self.broken_expr(sp);
        }
        self.depth += 1;
        let e = self.coalesce_expr();
        // HOOK fehlerunionen: `expression catch alternative` (errors.rs)
        let e = crate::errors::hook_catch(self, e);
        self.depth -= 1;
        e
    }

    /// Expression without a struct literal at top level (conditions).
    pub(crate) fn cond_expr(&mut self) -> Expr {
        let saved = self.no_struct_lit;
        self.no_struct_lit = true;
        let e = self.expr();
        self.no_struct_lit = saved;
        e
    }

    /// Expression inside brackets/arguments: struct literals are allowed there.
    /// Python-style slice `x[a:b]` (r712). Called with the current token at
    /// the first `:`; `lo` is the already parsed lower bound. The slice is
    /// sugar for the method call `x.slice(a as i64, b as i64)` (an omitted
    /// bound is `0` resp. `i64` max); `str`/`Span` implement `slice` in
    /// `std.str` with Python semantics (negative = from the end, clamped).
    pub(crate) fn slice_rest(&mut self, base: Expr, lo: Option<Expr>) -> Expr {
        // FvR-1: Rust spelling `x[a..b]`, `x[a..=b]`, `x[..b]`, `x[a..]` is the
        // same slice (no step form); `..=` makes the upper bound inclusive.
        let rust_range = self.at(&TokKind::DotDot);
        let colon = self.bump(); // ':' or '..'
        let inclusive = rust_range && self.take_range_eq();
        let hi_absent = self.at(&TokKind::RBracket) && !inclusive
            || !rust_range && self.at(&TokKind::Colon);
        let hi = if hi_absent {
            None
        } else {
            Some(self.nested_expr())
        };
        let hi = match hi {
            Some(h) if inclusive => Some(self.plus_one(h)),
            other => other,
        };
        // r738: `x[a:b:c]` -- extended slice with a step (a copy, see `slice_step`)
        let mut step: Option<Option<Expr>> = None;
        if !rust_range && self.at(&TokKind::Colon) {
            self.bump();
            step = Some(if self.at(&TokKind::RBracket) { None } else { Some(self.nested_expr()) });
        }
        let end = self.span();
        self.close(TokKind::RBracket, "after the slice");
        let sp = Parser::join(base.span, end);
        let bound = |p: &mut Parser, e: Option<Expr>, dflt: i128| -> Expr {
            let e = match e {
                Some(e) => e,
                None => p.mk(colon, ExprKind::Int(dflt)),
            };
            let esp = e.span;
            p.mk(esp, ExprKind::Cast(Box::new(e), TypeExpr::Named("i64".to_string(), esp)))
        };
        if let Some(st) = step {
            // r744: an omitted bound is marked by the `flags` argument (bit 0 =
            // start, bit 1 = stop), never by a magic value: every `i64` is a real bound
            let flags = lo.is_none() as i128 | ((hi.is_none() as i128) << 1);
            let a = bound(self, lo, 0);
            let b = bound(self, hi, 0);
            let c = bound(self, st, 1);
            let f = self.mk(colon, ExprKind::Int(flags));
            return self.mk(
                sp,
                ExprKind::Call(format!("{}{}", crate::impls::P_CALL, SLICE_STEP), vec![base, a, b, c, f], colon),
            );
        }
        let a = bound(self, lo, 0);
        let b = bound(self, hi, i64::MAX as i128);
        self.mk(
            sp,
            ExprKind::Call(format!("{}slice", crate::impls::P_CALL), vec![base, a, b], colon),
        )
    }

    /// After a `..`: consumes the `=` of `..=` when it follows DIRECTLY.
    pub(crate) fn take_range_eq(&mut self) -> bool {
        if !self.at(&TokKind::Assign) {
            return false;
        }
        let dd = self.toks.get(self.pos.wrapping_sub(1)).map(|t| t.span);
        let eq = self.span();
        match dd {
            Some(d) if d.line == eq.line && d.col + 2 == eq.col => {
                self.bump();
                true
            }
            _ => false,
        }
    }

    /// `e + 1`, the exclusive upper bound of an inclusive slice.
    fn plus_one(&mut self, e: Expr) -> Expr {
        let sp = e.span;
        let one = self.mk(sp, ExprKind::Int(1));
        self.mk(sp, ExprKind::Binary(BinOp::Add, Box::new(e), Box::new(one)))
    }

    pub(crate) fn nested_expr(&mut self) -> Expr {
        let saved = self.no_struct_lit;
        self.no_struct_lit = false;
        self.paren_depth += 1;
        let e = self.expr();
        self.paren_depth -= 1;
        self.no_struct_lit = saved;
        e
    }

    fn coalesce_expr(&mut self) -> Expr {
        crate::coalesce::parse(self)
    }

    pub(crate) fn or_expr(&mut self) -> Expr {
        let mut lhs = self.and_expr();
        while self.at(&TokKind::OrOr) && self.cont() {
            self.bump();
            self.no_q += 1;
            let rhs = self.and_expr();
            self.no_q -= 1;
            let sp = Parser::join(lhs.span, rhs.span);
            lhs = self.mk(sp, ExprKind::Binary(BinOp::LOr, Box::new(lhs), Box::new(rhs)));
        }
        lhs
    }

    fn and_expr(&mut self) -> Expr {
        let mut lhs = self.cmp_expr();
        while self.at(&TokKind::AndAnd) && self.cont() {
            self.bump();
            self.no_q += 1;
            let rhs = self.cmp_expr();
            self.no_q -= 1;
            let sp = Parser::join(lhs.span, rhs.span);
            lhs = self.mk(sp, ExprKind::Binary(BinOp::LAnd, Box::new(lhs), Box::new(rhs)));
        }
        lhs
    }

    fn cmp_op(k: &TokKind) -> Option<BinOp> {
        Some(match k {
            TokKind::EqEq => BinOp::Eq,
            TokKind::NotEq => BinOp::Ne,
            TokKind::Lt => BinOp::Lt,
            TokKind::Le => BinOp::Le,
            TokKind::Gt => BinOp::Gt,
            TokKind::Ge => BinOp::Ge,
            _ => return None,
        })
    }

    fn cmp_expr(&mut self) -> Expr {
        let lhs = self.add_expr();
        let op = match Parser::cmp_op(self.kind()) {
            Some(op) if self.cont() => op,
            // HOOK membership: `x in v` binds like a comparison (membership.rs)
            _ => return crate::membership::parse_tail(self, lhs),
        };
        self.bump();
        let rhs = self.add_expr();
        let sp = Parser::join(lhs.span, rhs.span);
        let mut res = self.mk(sp, ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)));
        // Comparisons are not associative (SPEC §10.1: exactly one comparison).
        while Parser::cmp_op(self.kind()).is_some() && self.cont() {
            let op2 = match Parser::cmp_op(self.kind()) {
                Some(o) => o,
                None => break,
            };
            self.error_here(format!(
                "comparisons are not chainable, put parentheses around the first comparison"
            ));
            self.bump();
            let rhs2 = self.add_expr();
            let sp2 = Parser::join(res.span, rhs2.span);
            res = self.mk(sp2, ExprKind::Binary(op2, Box::new(res), Box::new(rhs2)));
        }
        res
    }

    fn add_op(k: &TokKind) -> Option<BinOp> {
        Some(match k {
            TokKind::Plus => BinOp::Add,
            TokKind::Minus => BinOp::Sub,
            TokKind::Pipe => BinOp::Or,
            TokKind::Caret => BinOp::Xor,
            // ROUND 72: explicit wrap/saturate, same precedence as '+'/'-'
            // (SPEC section 13, item L9).
            TokKind::PlusPercent => BinOp::AddWrap,
            TokKind::MinusPercent => BinOp::SubWrap,
            TokKind::PlusPipe => BinOp::AddSat,
            TokKind::MinusPipe => BinOp::SubSat,
            _ => return None,
        })
    }

    pub(crate) fn add_expr(&mut self) -> Expr {
        let mut lhs = self.mul_expr();
        while let Some(op) = Parser::add_op(self.kind()).filter(|_| self.cont()) {
            self.bump();
            let rhs = self.mul_expr();
            let sp = Parser::join(lhs.span, rhs.span);
            lhs = self.mk(sp, ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)));
        }
        lhs
    }

    fn mul_op(k: &TokKind) -> Option<BinOp> {
        Some(match k {
            TokKind::Star => BinOp::Mul,
            TokKind::Slash => BinOp::Div,
            TokKind::Percent => BinOp::Rem,
            TokKind::Amp => BinOp::And,
            TokKind::Shl => BinOp::Shl,
            TokKind::Shr => BinOp::Shr,
            // ROUND 72: explicit wrap/saturate multiply, same precedence
            // as '*' (SPEC section 13, item L9).
            TokKind::StarPercent => BinOp::MulWrap,
            TokKind::StarPipe => BinOp::MulSat,
            _ => return None,
        })
    }

    fn mul_expr(&mut self) -> Expr {
        let mut lhs = self.unary();
        while let Some(op) = Parser::mul_op(self.kind()).filter(|_| self.cont()) {
            self.bump();
            let rhs = self.unary();
            let sp = Parser::join(lhs.span, rhs.span);
            lhs = self.mk(sp, ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)));
        }
        lhs
    }

    /// **ROUND REF** -- a parameter list in which `x: &T` / `x: inout T` are
    /// allowed: plain functions, generic templates, methods and closures.
    pub(crate) fn params_ref(&mut self) -> (Vec<Param>, Vec<crate::refparam::RefParam>) {
        self.ref_params.clear();
        self.param_pats.clear();
        self.allow_ref_params = true;
        let params = self.params();
        self.allow_ref_params = false;
        (params, std::mem::take(&mut self.ref_params))
    }

    /// **ROUND REF** -- after a body: rewrite the reference parameters and
    /// check that no `inout` is shared inside one call (exactly one).
    pub(crate) fn finish_body(
        &mut self,
        refs: &[crate::refparam::RefParam],
        body: &mut Block,
    ) {
        crate::refparam::desugar(refs, body, &mut self.next_id, self.dg);
        crate::refparam::check_exclusive(body, self.dg);
        let patterns = std::mem::take(&mut self.param_pats);
        crate::tuple_sugar::bind_params(self, patterns, body);
    }

    /// **ROUND REF** -- does the token after the current one begin a type
    /// (or an operand)? Used to tell the keyword-like `inout T` / `inout x`
    /// from a variable that happens to be called `inout`.
    fn next_starts_type(&self) -> bool {
        matches!(
            self.toks.get(self.pos + 1).map(|t| &t.kind),
            Some(TokKind::Ident(_)) | Some(TokKind::Star) | Some(TokKind::LBracket) | Some(TokKind::KwFn)
        )
    }

    pub(crate) fn unary(&mut self) -> Expr {
        // ROUND REF: `inout x` as an argument is the address of `x`.
        if matches!(self.kind(), TokKind::Ident(n) if n == "inout") && self.next_starts_type() {
            let start = self.bump();
            self.depth += 1;
            let inner = self.unary();
            self.depth -= 1;
            let sp = Parser::join(start, inner.span);
            return self.mk(sp, ExprKind::Unary(UnOp::InoutOf, Box::new(inner)));
        }
        let op = match self.kind() {
            TokKind::Minus => Some(UnOp::Neg),
            TokKind::Not => Some(UnOp::Not),
            TokKind::Tilde => Some(UnOp::BitNot),
            TokKind::Amp => Some(UnOp::AddrOf),
            TokKind::Star => Some(UnOp::Deref),
            _ => None,
        };
        match op {
            None => self.postfix(),
            Some(op) => {
                if self.too_deep() {
                    let sp = self.span();
                    return self.broken_expr(sp);
                }
                let start = self.bump();
                self.depth += 1;
                let mut inner = self.unary();
                self.depth -= 1;
                if op == UnOp::AddrOf {
                    inner = crate::foreach::hold_slice(self, inner, start);
                }
                let sp = Parser::join(start, inner.span);
                self.mk(sp, ExprKind::Unary(op, Box::new(inner)))
            }
        }
    }

    /// r725 -- `e?` for `Option[T]`: `e` is evaluated into a hidden `let __q#L_C`
    /// in front of the statement; `!__q#L_C.has` returns `opt_none[U]()` from the
    /// enclosing function (which must return `Option[U]`); the value is `__q#L_C.val`.
    fn question_op(&mut self, e: Expr, q: Span) -> Expr {
        if self.span().line == q.line
            && matches!(
                self.kind(),
                TokKind::Int(_) | TokKind::Float(..) | TokKind::FloatF32(_) | TokKind::Ident(_) | TokKind::Str(..) | TokKind::FStr(_) | TokKind::KwTrue | TokKind::KwFalse
            )
        {
            self.dg.error_note(
                q,
                "'?' is not a conditional operator",
                "write 'if cond { a } else { b }' instead of 'cond ? a : b'",
            );
            self.recovering = true; // the 'a : b' tail would only be reported again
            return e;
        }
        if self.stmt_depth == 0 || self.no_q > 0 {
            self.dg.error_note(
                q,
                "'?' is not allowed here",
                "use it in a statement, not in the right side of '&&' / '||', a 'while' condition or a lambda expression",
            );
            return e;
        }
        let ret = match self.cur_ret.clone() {
            Some(r) => r,
            None => {
                self.dg.error_note(q, "'?' needs a function that returns 'Option[T]'", "this function has no declared result type");
                return e;
            }
        };
        let none_call = match crate::sema_generic::option_none_call(self, &ret, q) {
            Some(c) => c,
            None => {
                self.dg.error_note(q, "'?' needs a function that returns 'Option[T]'", "the result type of the enclosing function is not an Option (import std.option)");
                return e;
            }
        };
        let tmp = format!("__q#{}_{}", q.line, q.col);
        let span = Parser::join(e.span, q);
        self.qpend.push((tmp.clone(), e, Some(none_call)));
        let base = self.mk(span, ExprKind::Ident(tmp));
        self.mk(span, ExprKind::Field(Box::new(base), "val".to_string(), q))
    }

    fn postfix(&mut self) -> Expr {
        let e = self.primary();
        self.postfix_from(e, false)
    }

    /// The postfix operators behind `e`. Inside an optional chain a plain `?`
    /// ends the chain: it applies to the chain as a whole.
    pub(crate) fn postfix_from(&mut self, mut e: Expr, in_chain: bool) -> Expr {
        loop {
            if !self.cont() {
                return e;
            }
            match self.kind() {
                TokKind::Dot => {
                    self.bump();
                    // HOOK gc: checked downcast `x.as?[C]` (gc.rs)
                    if let Some(g) = crate::gc::hook_postfix(self, &e) {
                        e = g;
                        continue;
                    }
                    // ROUND TUPLES -- `t.0`: the lexer reads the digits behind a
                    // `.` as an integer (lexer.rs::tuple_index).
                    let index_name = match self.kind() {
                        TokKind::Int(v) => Some(v.to_string()),
                        _ => None,
                    };
                    if let Some(name) = index_name {
                        let sp = self.bump();
                        let full = Parser::join(e.span, sp);
                        e = self.mk(full, ExprKind::Field(Box::new(e), name, sp));
                        continue;
                    }
                    match self.ident("after '.' in the field access") {
                        Some((name, sp)) => {
                            // HOOK impl: `x.m(args)` is a method call,
                            // no field access (impls.rs, round 45)
                            if let Some(m) = crate::impls::hook_method_call(self, &e, &name, sp) {
                                e = m;
                                continue;
                            }
                            let full = Parser::join(e.span, sp);
                            e = self.mk(full, ExprKind::Field(Box::new(e), name, sp));
                        }
                        None => return e,
                    }
                }
                TokKind::LBracket => {
                    // HOOK types: generic call `foo[i32](..)` (sema_generic.rs)
                    if let Some(g) = crate::sema_generic::hook_generic_call(self, &e) {
                        e = g;
                        continue;
                    }
                    let start = self.bump();
                    // HOOK slice (r712): `x[a:b]`, `x[a:]`, `x[:b]`, `x[:]` and the `..` spelling
                    if self.at(&TokKind::Colon) || self.at(&TokKind::DotDot) {
                        e = self.slice_rest(e, None);
                        continue;
                    }
                    let idx = self.nested_expr();
                    if self.at(&TokKind::Colon) || self.at(&TokKind::DotDot) {
                        e = self.slice_rest(e, Some(idx));
                        continue;
                    }
                    let end = self.span();
                    if !self.close(TokKind::RBracket, "after the index") {
                        let sp = Parser::join(e.span, start);
                        return self.mk(sp, ExprKind::Index(Box::new(e), Box::new(idx)));
                    }
                    let sp = Parser::join(e.span, end);
                    e = self.mk(sp, ExprKind::Index(Box::new(e), Box::new(idx)));
                }
                TokKind::LParen => {
                    let lp = self.span();
                    let name = match &e.kind {
                        ExprKind::Ident(n) => n.clone(),
                        // HOOK callidx (r728): `v[i](x)`, `s.f[i](x)`,
                        // `(expr)(x)` -- the callee is an expression holding
                        // a function value; it travels as the receiver of
                        // the hidden method `__call` (impls.rs).
                        _ => {
                            self.bump();
                            let (args, end) = self.call_args("after the argument list");
                            let sp = Parser::join(e.span, end);
                            let mut all = Vec::with_capacity(args.len() + 1);
                            let cs = e.span;
                            all.push(e);
                            all.extend(args);
                            e = self.mk(
                                sp,
                                ExprKind::Call(format!("{}{}", crate::impls::P_CALL, crate::impls::CALL_VALUE), all, cs),
                            );
                            continue;
                        }
                    };
                    self.bump();
                    let (args, end) = self.call_args("after the argument list");
                    let sp = Parser::join(e.span, end);
                    let _ = lp;
                    // HOOK env: `__env_or(…)` / `__env_has(…)` do not become
                    // a call at all — they become the LITERAL they stand
                    // for, here and now (env.rs, round FIRN-ENV).
                    if crate::env::is_env_call(&name) {
                        e = self.env_call(&name, &args, sp);
                    } else if crate::include::is_include_call(&name) {
                        // Round GAPS (include.rs): the file's octets, now.
                        e = self.include_call(&args, sp);
                    } else {
                        e = self.mk(sp, ExprKind::Call(name, args, e.span));
                    }
                }
                TokKind::Question if crate::coalesce::at_chain(self) => {
                    let q = self.bump();
                    e = crate::coalesce::chain(self, e, q);
                }
                TokKind::Question if !in_chain => {
                    let q = self.bump();
                    e = self.question_op(e, q);
                }
                TokKind::KwAs => {
                    self.bump();
                    // Round GAPS (wrapcast.rs): `x as% T`, never checked.
                    let wrapping = self.at(&TokKind::Percent);
                    if wrapping {
                        self.bump();
                    }
                    match self.parse_type() {
                        Some(t) => {
                            let sp = Parser::join(e.span, t.span());
                            e = self.mk(sp, ExprKind::Cast(Box::new(e), t));
                            if wrapping {
                                e = self.mk(
                                    sp,
                                    ExprKind::Call(crate::wrapcast::NAME.to_string(), vec![e], sp),
                                );
                            }
                        }
                        None => return e,
                    }
                }
                _ => return e,
            }
        }
    }

    /// Argument list after the '(' has been consumed. Yields the arguments and
    /// the position of the closing bracket (or of the offending token).
    pub(crate) fn call_args(&mut self, ctx: &str) -> (Vec<Expr>, Span) {
        let mut args = Vec::new();
        loop {
            if self.at(&TokKind::RParen) || self.at_eof() {
                break;
            }
            let before = self.pos;
            // r664: named argument `name: expr`
            // (`A::B` is two colons: only a single colon names an argument)
            let named = match (
                self.kind(),
                self.toks.get(self.pos + 1).map(|t| &t.kind),
                self.toks.get(self.pos + 2).map(|t| &t.kind),
            ) {
                (TokKind::Ident(n), Some(TokKind::Colon), t2) if !matches!(t2, Some(TokKind::Colon)) => {
                    Some(n.clone())
                }
                _ => None,
            };
            let a = if let Some(n) = named {
                let nsp = self.bump();
                self.bump(); // ':'
                let v = self.nested_expr();
                let sp = Parser::join(nsp, v.span);
                self.mk(sp, ExprKind::Named(n, Box::new(v), nsp))
            } else {
                self.nested_expr()
            };
            args.push(a);
            if self.recovering {
                break;
            }
            if !self.eat(&TokKind::Comma) {
                break;
            }
            if self.pos == before {
                self.bump();
            }
        }
        let end = self.span();
        self.close(TokKind::RParen, ctx);
        (args, end)
    }

    pub(crate) fn primary(&mut self) -> Expr {
        // HOOK fehlerunionen: `try expression` (errors.rs)
        if let Some(e) = crate::errors::hook_primary(self) {
            return e;
        }
        // HOOK types: `Enum::Variant(..)` and `Vec[i32]{..}` (sema_match.rs)
        if let Some(e) = crate::sema_match::hook_primary(self) {
            return e;
        }
        // HOOK sizeof: `size_of[T]()` (sizeof.rs)
        if let Some(e) = crate::sizeof::hook_primary(self) {
            return e;
        }
        // HOOK kern: `asm("…", <asm_op>, out("rax"), clobber("memory"))`
        // (core.rs, round 52). Only when `asm` is followed immediately by `(`
        // and a string literal — otherwise `asm` stays an identifier.
        if let Some(e) = crate::core::hook_primary(self) {
            return e;
        }
        // HOOK gc: `gc C{…}`, `gc_null[C]()`, `weak_null[C]()` (gc.rs)
        if let Some(e) = crate::gc::hook_primary(self) {
            return e;
        }
        // HOOK lambda: `|x| expr` / `gc |x| { .. }` (lambda.rs, r715)
        if let Some(e) = crate::lambda::hook_primary(self) {
            return e;
        }
        // HOOK fnval: the closure literal `fn(…) { … }` / `gc fn(…) { … }`
        // (fnval.rs, round 58)
        if let Some(e) = crate::fnval::hook_primary(self) {
            return e;
        }
        // HOOK ifexpr: `if c { a } else { b }` as an expression.
        if let Some(e) = crate::ifexpr::hook_primary(self) {
            return e;
        }
        // ROUND 70: `++`/`--` inside an expression. Instead of a clueless
        // "expected an expression" the message says what the language does
        // and does not have.
        if matches!(self.kind(), TokKind::PlusPlus | TokKind::MinusMinus) {
            let word = self.kind().text();
            let sp = self.bump();
            self.dg.error_note(
                sp,
                format!("'{}' is a statement, not an expression", word),
                "write it on a line of its own; there is no 'y = x++' here, because prefix and postfix inside an expression are a source of error",
            );
            return self.broken_expr(sp);
        }
        match self.kind().clone() {
            TokKind::Int(v) => {
                let sp = self.bump();
                self.mk(sp, ExprKind::Int(v))
            }
            TokKind::Float(bits, single) => {
                let sp = self.bump();
                self.mk(sp, ExprKind::Float(bits, single))
            }
            TokKind::FloatF32(bits) => {
                let sp = self.bump();
                self.mk(sp, ExprKind::FloatF32(bits))
            }
            TokKind::FStr(raw) => {
                let sp = self.bump();
                let raw = raw.clone();
                self.interpolation(sp, &raw)
            }
            // STRING LITERAL -> array literal.
            //
            // `"abc"` becomes `[97, 98, 99]`, `u"abc"` the UTF-16 code
            // units. The type is therefore `[u8; N]` or `[u16; N]`, and
            // everything further — type check, lowering, code generation — is
            // there already. The price is stated honestly (SPEC §14.1.str,
            // S8): the data land as a sequence of single store instructions
            // in the frame, not in `.rodata`. For the source text the gain is
            // big nonetheless: `var m: [u8; 12] = "firn-gc: …"` instead of an
            // octet list computed by hand.
            TokKind::Str(_, val) => {
                let sp = self.bump();
                let mut elems: Vec<Expr> = Vec::new();
                let mut wide = false;
                match val {
                    crate::strings::LitValue::Octets(v) => {
                        for b in v {
                            elems.push(self.mk(sp, ExprKind::Int(b as i128)));
                        }
                    }
                    crate::strings::LitValue::Units(v) => {
                        wide = true;
                        for u in v {
                            elems.push(self.mk(sp, ExprKind::Int(u as i128)));
                        }
                    }
                }
                // ROUND 70: the empty literal is no longer an error HERE —
                // `""` is a valid, empty `str`. Where an array is wanted the
                // same message comes from the type check, which is the only
                // place that knows the context (strtype.rs::check_text).
                let lit = self.mk(sp, ExprKind::ArrayLit(elems));
                self.mk(sp, ExprKind::Text(wide, Box::new(lit)))
            }
            TokKind::KwTrue => {
                let sp = self.bump();
                self.mk(sp, ExprKind::Bool(true))
            }
            TokKind::KwFalse => {
                let sp = self.bump();
                self.mk(sp, ExprKind::Bool(false))
            }
            TokKind::LParen => {
                let start = self.bump();
                let e = self.nested_expr();
                // ROUND TUPLES -- `(a, b, ..)`: a tuple literal. It is read
                // as a struct literal with a name no source can write and
                // fields called `0`, `1`, .. (ast::TUPLE_LIT); the type
                // checker finds the struct from the types of the elements.
                if self.at(&TokKind::Comma) && !self.recovering {
                    let mut elems = vec![e];
                    while self.eat(&TokKind::Comma) {
                        if self.at(&TokKind::RParen) {
                            break;
                        }
                        elems.push(self.nested_expr());
                        if self.recovering {
                            break;
                        }
                    }
                    let end = self.span();
                    self.close(TokKind::RParen, "after the elements of a tuple");
                    let sp = Parser::join(start, end);
                    if elems.len() < 2 && !self.recovering {
                        self.dg.error_note(
                            sp,
                            "a tuple has at least two elements",
                            "`(a,)` is no tuple; write `(a, b)`, or `a` for a single value",
                        );
                        self.recovering = true;
                    }
                    let fields: Vec<(String, Expr, Span)> = elems
                        .into_iter()
                        .enumerate()
                        .map(|(i, x)| {
                            let xs = x.span;
                            (i.to_string(), x, xs)
                        })
                        .collect();
                    return self.mk(sp, ExprKind::StructLit(crate::ast::TUPLE_LIT.to_string(), fields, start));
                }
                self.close(TokKind::RParen, "after the parenthesized expression");
                e
            }
            TokKind::LBracket => {
                // r751: untyped comprehension `[e for ..]` -- element type inferred in lambda.rs
                if !self.recovering {
                    if let Some(e) = self.coll_infer_expr() {
                        return e;
                    }
                }
                let start = self.bump();
                let mut elems = Vec::new();
                // `[value; N]` — repeat literal
                if !self.at(&TokKind::RBracket) && !self.at_eof() {
                    let first = self.nested_expr();
                    if self.at(&TokKind::KwFor) && !self.recovering {
                        let sp = self.span();
                        self.dg.error_note(
                            sp,
                            "a comprehension needs a declared collection type",
                            "write `let xs: Vec[T] = [e for x in v]` (or `return [..]` in a function returning `Vec[T]`); the element type is not inferred",
                        );
                        self.recovering = true;
                    }
                    if self.at(&TokKind::Semi) && !self.recovering {
                        self.bump();
                        let count = self.nested_expr();
                        let end = self.span();
                        self.close(TokKind::RBracket, "after the length of the repetition literal");
                        let sp = Parser::join(start, end);
                        return self
                            .mk(sp, ExprKind::ArrayRepeat(Box::new(first), Box::new(count)));
                    }
                    let done = self.recovering || !self.eat(&TokKind::Comma);
                    elems.push(first);
                    if done {
                        let end = self.span();
                        self.close(TokKind::RBracket, "after the elements of the array literal");
                        let sp = Parser::join(start, end);
                        return self.mk(sp, ExprKind::ArrayLit(elems));
                    }
                }
                loop {
                    if self.at(&TokKind::RBracket) || self.at_eof() {
                        break;
                    }
                    let before = self.pos;
                    let e = self.nested_expr();
                    elems.push(e);
                    if self.recovering {
                        break;
                    }
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                    if self.pos == before {
                        self.bump();
                    }
                }
                let end = self.span();
                self.close(TokKind::RBracket, "after the elements of the array literal");
                let sp = Parser::join(start, end);
                self.mk(sp, ExprKind::ArrayLit(elems))
            }
            // r751: untyped dict / set comprehension `{k: v for ..}` / `{e for ..}`
            TokKind::LBrace if !self.recovering && self.coll_infer_kind().is_some() => {
                let at = self.span();
                match self.coll_infer_expr() {
                    Some(e) => e,
                    None => self.mk(at, ExprKind::Int(0)),
                }
            }
            TokKind::KwSyscall => {
                let start = self.bump();
                self.expect(TokKind::LParen, "after 'syscall'");
                let (args, end) = self.call_args("after the arguments of 'syscall'");
                let sp = Parser::join(start, end);
                self.mk(sp, ExprKind::Syscall(args))
            }
            TokKind::Ident(name) => {
                let sp = self.bump();
                let (name, sp) = self.qualify(name, sp);
                let name = self.local_fns.resolve(name);
                if self.at(&TokKind::LBrace) && !self.no_struct_lit {
                    return crate::struct_lit::parse(self, name, sp);
                }
                self.mk(sp, ExprKind::Ident(name))
            }
            other => {
                if !self.recovering {
                    self.error_here(format!(
                        "expected an expression, found '{}'",
                        other.text()
                    ));
                }
                let sp = self.span();
                self.broken_expr(sp)
            }
        }
    }

    // ------------------------------------------------------------- Statements

    pub(crate) fn block(&mut self, ctx: &str) -> Block {
        let start = self.span();
        if self.too_deep() {
            return Block { stmts: Vec::new(), span: start, end: start };
        }
        if !self.expect(TokKind::LBrace, ctx) {
            self.recovering = false;
            return Block { stmts: Vec::new(), span: start, end: start };
        }
        self.depth += 1;
        // r751: statements hoisted by the condition in front of this block (`if f(<comprehension>) {`)
        // belong in front of the statement that owns the block, not into it
        let outer_hoist = std::mem::take(&mut self.hoist);
        let local_mark = self.local_fns.mark();
        let mut stmts = Vec::new();
        loop {
            if self.at(&TokKind::RBrace) {
                break;
            }
            if self.at_eof() {
                if !self.recovering {
                    self.error_here("expected '}' at the end of the block, found 'end of file'");
                }
                break;
            }
            if self.eat(&TokKind::Semi) {
                continue;
            }
            if self.dg.is_full() {
                // Avoid a flood of errors: skip the rest of the block.
                while !self.at(&TokKind::RBrace) && !self.at_eof() {
                    self.bump();
                }
                break;
            }
            let before = self.pos;
            let s = self.stmt();
            // Hidden text segments of the interpolation stand BEFORE the
            // statement that contains their interpolation.
            if !self.hoist.is_empty() {
                stmts.append(&mut self.hoist);
            }
            if !self.pre.is_empty() {
                stmts.append(&mut self.pre);
            }
            stmts.push(s);
            // ROUND TUPLES: the bindings of `let (a, b) = ..`
            if !self.after.is_empty() {
                stmts.append(&mut self.after);
            }
            if self.pos == before {
                self.bump();
            }
        }
        let end = self.span();
        self.eat(&TokKind::RBrace);
        self.depth -= 1;
        self.hoist = outer_hoist;
        self.local_fns.release(local_mark);
        Block { stmts, span: Parser::join(start, end), end }
    }

    /// End of a statement: ';' or line break or '}'.
    pub(crate) fn end_stmt(&mut self) {
        if self.recovering {
            self.recovering = false;
            self.sync_stmt();
            return;
        }
        let mut got = false;
        while self.at(&TokKind::Semi) {
            self.bump();
            got = true;
        }
        if got || self.at(&TokKind::RBrace) || self.at_eof() || self.at_line_start() {
            return;
        }
        if self.arm_depth == self.depth && self.at(&TokKind::Comma) {
            return;
        }
        // ROUND 70: `let y = x++`. The statement is over, and a `++` follows
        // - that is the postfix form inside an expression, and it does not
        // exist here. The message says so instead of only complaining about
        // the missing end of line.
        if matches!(self.kind(), TokKind::PlusPlus | TokKind::MinusMinus) {
            let word = self.kind().text();
            let sp = self.span();
            self.dg.error_note(
                sp,
                format!("'{}' is a statement, not an expression", word),
                "write it on a line of its own; there is no 'y = x++' here, because prefix and postfix inside an expression are a source of error",
            );
            self.recovering = false;
            self.sync_stmt();
            return;
        }
        self.error_here(format!(
            "expected ';' or an end of line after the statement, found '{}'",
            self.kind().text()
        ));
        self.recovering = false;
        self.sync_stmt();
    }

    pub(crate) fn stmt(&mut self) -> Stmt {
        let start = self.span();
        if self.too_deep() {
            return Stmt::Error(start);
        }
        self.depth += 1;
        let outer = std::mem::take(&mut self.qpend);
        self.stmt_depth += 1;
        let s = self.stmt_inner(start);
        self.stmt_depth -= 1;
        let mine = std::mem::replace(&mut self.qpend, outer);
        self.depth -= 1;
        // r725: `?` operands run (and may leave the function) before the statement
        for (tmp, inner, none_call) in mine {
            let sp = inner.span;
            let has = self.opt_has(&tmp, sp);
            let not = self.mk(sp, ExprKind::Unary(UnOp::Not, Box::new(has)));
            self.pre.push(Stmt::Let { name: tmp, mutable: false, ty: None, init: inner, span: sp });
            if let Some(none_call) = none_call {
                let ret = Block { stmts: vec![Stmt::Return { value: Some(none_call), span: sp }], span: sp, end: sp };
                self.pre.push(Stmt::If { cond: not, then: ret, els: None, span: sp });
            }
        }
        s
    }

    /// r725 -- a statement parsed where nothing drains `pre` (`defer`, `else if`).
    fn stmt_no_pre(&mut self, what: &str) -> Stmt {
        let s = self.stmt();
        if !self.pre.is_empty() {
            let sp = s.span();
            self.pre.clear();
            self.dg.error(sp, format!("'?' is not allowed in {}", what));
        }
        s
    }

    /// `defer <statement>` — the statement runs when the enclosing block is
    /// left (SPEC §5.1). Allowed is both a block (`defer { … }`) and a single
    /// statement (`defer close(fd)`).
    fn defer_stmt(&mut self, only_error: bool) -> Stmt {
        let word = if only_error { "errdefer" } else { "defer" };
        let start = self.bump();
        if self.at_eof() {
            self.error_here(format!("the deferred statement is missing after '{}'", word));
            return Stmt::Error(start);
        }
        let inner = self.stmt_no_pre("a 'defer' statement");
        let sp = Parser::join(start, inner.span());
        Stmt::Defer(Box::new(inner), only_error, sp)
    }

    /// r749: `with NAME = expr { .. }` starts here (`with` is no keyword: it is the word
    /// `with` followed by `NAME =`, so `with` stays a usable identifier).
    fn at_with_stmt(&self) -> bool {
        matches!(self.kind(), TokKind::Ident(n) if n == "with")
            && matches!(self.toks.get(self.pos + 1), Some(t) if matches!(t.kind, TokKind::Ident(_)))
            && matches!(self.toks.get(self.pos + 2), Some(t) if t.kind == TokKind::Assign)
    }

    /// r749: `with NAME = expr { body }` is the block
    /// `{ var NAME = expr; defer NAME.close(); body }` (`var`: closing writes to it); several bindings
    /// (`with a = x, b = y { .. }`) nest in source order, so they close in reverse.
    fn with_stmt(&mut self) -> Stmt {
        let start = self.bump(); // 'with'
        let mut items: Vec<(String, Span, Expr)> = Vec::new();
        loop {
            let (name, nsp) = match self.ident("after 'with'") {
                Some(x) => x,
                None => break,
            };
            if !self.expect(TokKind::Assign, "after the name in a 'with' statement") {
                break;
            }
            let init = self.cond_expr();
            items.push((name, nsp, init));
            if self.recovering || !self.eat(&TokKind::Comma) {
                break;
            }
        }
        if self.recovering || items.is_empty() {
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        let body = self.block("after the 'with' header");
        let mut stmts: Vec<Stmt> = Vec::new();
        for (name, nsp, init) in items {
            let sp = Parser::join(nsp, init.span);
            stmts.push(Stmt::Let { name: name.clone(), mutable: true, ty: None, init, span: sp });
            let recv = self.mk(nsp, ExprKind::Ident(name));
            let call = self.mk(
                nsp,
                ExprKind::Call(format!("{}close", crate::impls::P_CALL), vec![recv], nsp),
            );
            stmts.push(Stmt::Defer(Box::new(Stmt::Expr(call)), false, nsp));
        }
        let sp = Parser::join(start, body.span);
        stmts.extend(body.stmts);
        Stmt::Block(Block { stmts, span: sp, end: body.end })
    }

    fn stmt_inner(&mut self, start: Span) -> Stmt {
        if self.at_with_stmt() {
            return self.with_stmt();
        }
        // HOOK types: `match` statement (sema_match.rs)
        if let Some(s) = crate::sema_match::hook_stmt(self) {
            return s;
        }
        // HOOK localfn: a local `fn`, `_ = e`
        if let Some(s) = crate::localfn::hook_stmt(self) {
            return s;
        }
        match self.kind().clone() {
            TokKind::KwLet | TokKind::KwVar => self.let_stmt(),
            TokKind::KwIf => self.if_stmt(),
            TokKind::KwWhile => self.while_stmt(),
            TokKind::KwFor => self.for_stmt(),
            TokKind::KwBreak | TokKind::KwContinue => self.jump_stmt(),
            TokKind::KwDefer => self.defer_stmt(false),
            TokKind::KwErrDefer => self.defer_stmt(true),
            TokKind::KwReturn => self.return_stmt(),
            TokKind::LBrace => Stmt::Block(self.block("at the start of a block")),
            TokKind::Ident(ref w) if w == "unsafe" && matches!(self.toks.get(self.pos + 1).map(|t| &t.kind), Some(TokKind::LBrace)) => {
                self.bump();
                let b = self.block("after 'unsafe'");
                crate::unsafety::mark(b.span);
                Stmt::Block(b)
            }
            TokKind::KwFn | TokKind::KwStruct | TokKind::KwConst | TokKind::KwExtern => {
                self.error_here(format!(
                    "'{}' is only allowed at top level, not inside a function body",
                    self.kind().text()
                ));
                self.recovering = false;
                self.bump();
                self.sync_stmt();
                Stmt::Error(start)
            }
            _ => {
                let e = self.expr();
                // ROUND 70: `x += e` and `x++`. Both are STATEMENTS - the
                // parser sees them only here, and that is exactly why there
                // is no `y = x++`.
                if let Some(op) = compound_op(self.kind()) {
                    if !self.recovering {
                        self.bump();
                        let v = self.expr();
                        let sp = Parser::join(start, v.span);
                        self.end_stmt();
                        return Stmt::AssignOp { target: e, op, value: v, span: sp };
                    }
                }
                if matches!(self.kind(), TokKind::PlusPlus | TokKind::MinusMinus)
                    && !self.recovering
                {
                    let up = matches!(self.kind(), TokKind::PlusPlus);
                    let end = self.bump();
                    let sp = Parser::join(start, end);
                    self.end_stmt();
                    return Stmt::Step { target: e, up, span: sp };
                }
                if self.at(&TokKind::Assign) && !self.recovering {
                    self.bump();
                    let v = self.expr();
                    let sp = Parser::join(start, v.span);
                    self.end_stmt();
                    // r738: `x[a:b] = other` -- slice assignment is the method call
                    // `x.slice_assign(a, b, other)`
                    if let ExprKind::Call(cn, cargs, ccol) = &e.kind {
                        if cn == &format!("{}slice", crate::impls::P_CALL) && cargs.len() == 3 {
                            let mut all = cargs.clone();
                            all.push(v);
                            let call = self.mk(
                                sp,
                                ExprKind::Call(format!("{}{}", crate::impls::P_CALL, SLICE_ASSIGN), all, *ccol),
                            );
                            return Stmt::Expr(call);
                        }
                        if cn == &format!("{}{}", crate::impls::P_CALL, SLICE_STEP) && cargs.len() == 5 {
                            // r744: `x[a:b:c] = w` is `x.slice_assign(a, b, c, flags, w)`
                            let mut all = cargs.clone();
                            all.push(v);
                            let call = self.mk(
                                sp,
                                ExprKind::Call(format!("{}{}", crate::impls::P_CALL, SLICE_ASSIGN), all, *ccol),
                            );
                            return Stmt::Expr(call);
                        }
                    }
                    match &e.kind {
                        // HOOK tuples: `(a, b) = f()` (tuple_sugar.rs)
                        ExprKind::StructLit(name, places, _) if name == crate::ast::TUPLE_LIT => {
                            crate::tuple_sugar::assign(self, places, v, sp)
                        }
                        _ => Stmt::Assign { target: e, value: v, span: sp },
                    }
                } else if crate::coalesce::at_fill(self) {
                    crate::coalesce::fill_stmt(self, e)
                } else {
                    let broken = self.recovering;
                    self.end_stmt();
                    if broken {
                        Stmt::Error(start)
                    } else {
                        crate::coalesce::discard(self, e)
                    }
                }
            }
        }
    }

    /// **ROUND TUPLES** -- the pattern of `let (a, b) = ..`: names, `_` and
    /// nested tuples. Anything else is refused at the spot.
    pub(crate) fn tuple_pattern(&mut self) -> Option<TuplePat> {
        match self.kind().clone() {
            TokKind::LParen => {
                let start = self.bump();
                let mut elems = Vec::new();
                loop {
                    if self.at(&TokKind::RParen) {
                        break;
                    }
                    elems.push(self.tuple_pattern()?);
                    if self.eat(&TokKind::Comma) {
                        continue;
                    }
                    break;
                }
                let end = self.span();
                if !self.expect(TokKind::RParen, "after the names of a tuple pattern") {
                    return None;
                }
                let sp = Parser::join(start, end);
                if elems.len() < 2 {
                    self.dg.error_note(
                        sp,
                        "a tuple pattern has at least two names",
                        "write `let (a, b) = ..`",
                    );
                    self.recovering = true;
                    return None;
                }
                Some(TuplePat::Tuple(elems, sp))
            }
            TokKind::Ident(n) => {
                let sp = self.bump();
                if n == "_" {
                    Some(TuplePat::Skip)
                } else {
                    Some(TuplePat::Name(n, sp))
                }
            }
            other => {
                if !self.recovering {
                    self.error_here(format!(
                        "expected a name, `_` or a tuple pattern, found '{}'",
                        other.text()
                    ));
                }
                None
            }
        }
    }

    /// `let (a, b) = e` is `let t = e; let a = t.0; let b = t.1`. The
    /// hidden `t` carries the number of names in its own name
    /// (`__tup#<id>#<n>`): the type checker refuses a tuple of another size
    /// there (`sema.rs::check_stmt`).
    fn tuple_bindings(&mut self, pat: &TuplePat, tmp: &str, mutable: bool, out: &mut Vec<Stmt>) {
        let elems = match pat {
            TuplePat::Tuple(e, _) => e,
            _ => return,
        };
        for (i, sub) in elems.iter().enumerate() {
            let sp = match sub {
                TuplePat::Name(_, sp) => *sp,
                TuplePat::Tuple(_, sp) => *sp,
                TuplePat::Skip => continue,
            };
            let base = self.mk(sp, ExprKind::Ident(tmp.to_string()));
            let field = self.mk(sp, ExprKind::Field(Box::new(base), i.to_string(), sp));
            match sub {
                TuplePat::Name(n, nsp) => out.push(Stmt::Let {
                    name: n.clone(),
                    mutable,
                    ty: None,
                    init: field,
                    span: *nsp,
                }),
                TuplePat::Tuple(inner, isp) => {
                    let sub_tmp = format!("__tup#{}#{}", self.tup_seq, inner.len());
                    self.tup_seq += 1;
                    out.push(Stmt::Let {
                        name: sub_tmp.clone(),
                        mutable: false,
                        ty: None,
                        init: field,
                        span: *isp,
                    });
                    self.tuple_bindings(sub, &sub_tmp, mutable, out);
                }
                TuplePat::Skip => {}
            }
        }
    }

    fn let_stmt(&mut self) -> Stmt {
        let start = self.span();
        let mutable = self.at(&TokKind::KwVar);
        let kw = self.kind().text();
        self.bump();
        // ROUND TUPLES -- `let (a, b) = f()`
        if self.at(&TokKind::LParen) {
            return self.let_tuple(start, mutable, &kw);
        }
        let name = match self.ident(&format!("after '{}'", kw)) {
            Some((n, at)) => {
                crate::localfn::reject_shadow(self, &n, at);
                n
            }
            None => {
                self.recovering = false;
                self.sync_stmt();
                return Stmt::Error(start);
            }
        };
        let ty = if self.eat(&TokKind::Colon) {
            // ROUND 79: `[T; _]` is allowed HERE and only here -- an
            // initializer is coming to take the length from.
            self.infer_len_ok = true;
            let parsed = self.parse_type();
            self.infer_len_ok = false;
            match parsed {
                Some(t) => Some(t),
                None => {
                    self.recovering = false;
                    self.sync_stmt();
                    return Stmt::Error(start);
                }
            }
        } else {
            None
        };
        if !self.expect(TokKind::Assign, &format!("after the name in a '{}' statement", kw)) {
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        // wf-py: `let x: Vec[T] = [..]` / `Dict[V] = {..}` (collsugar.rs)
        if let Some(t) = &ty {
            if !self.recovering {
                let dest = crate::collsugar::CollDest::Let { name: name.clone(), span: start };
                if let Some(s) = self.coll_init(&t.clone(), dest) {
                    return s;
                }
            }
        }
        let init = self.expr();
        let broken = self.recovering;
        let sp = Parser::join(start, init.span);
        self.end_stmt();
        // ROUND 79: `[T; _]` — now that the initializer has been read, the
        // length is known.
        let ty = match ty {
            Some(t) => match self.fill_in_length(t, &init) {
                Some(t) => Some(t),
                None => return Stmt::Error(start),
            },
            None => None,
        };
        if broken {
            Stmt::Error(start)
        } else {
            Stmt::Let { name, mutable, ty, init, span: sp }
        }
    }

    fn let_tuple(&mut self, start: Span, mutable: bool, kw: &str) -> Stmt {
        let pat = match self.tuple_pattern() {
            Some(p) => p,
            None => {
                self.recovering = false;
                self.sync_stmt();
                return Stmt::Error(start);
            }
        };
        let ty = if self.eat(&TokKind::Colon) {
            match self.parse_type() {
                Some(t) => Some(t),
                None => {
                    self.recovering = false;
                    self.sync_stmt();
                    return Stmt::Error(start);
                }
            }
        } else {
            None
        };
        if !self.expect(TokKind::Assign, &format!("after the pattern in a '{}' statement", kw)) {
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        let init = self.expr();
        let broken = self.recovering;
        let sp = Parser::join(start, init.span);
        self.end_stmt();
        if broken {
            return Stmt::Error(start);
        }
        let n = match &pat {
            TuplePat::Tuple(e, _) => e.len(),
            _ => 0,
        };
        let tmp = format!("__tup#{}#{}", self.tup_seq, n);
        self.tup_seq += 1;
        let mut extra = Vec::new();
        self.tuple_bindings(&pat, &tmp, mutable, &mut extra);
        self.after.append(&mut extra);
        Stmt::Let { name: tmp, mutable: false, ty, init, span: sp }
    }

    /// **ROUND 79** — replaces the `_` of an array length with the number of
    /// elements of the initializer (gap 10 of `docs/ROUND66.md`).
    ///
    /// Only the OUTERMOST length: `[[u8; _]; 3]` stays an error, because the
    /// inner one would have to come out of the elements of the elements and
    /// nothing in this language writes that down today.
    fn fill_in_length(&mut self, t: TypeExpr, init: &Expr) -> Option<TypeExpr> {
        let (elem, len, span) = match t {
            TypeExpr::Array { elem, len, span } => (elem, len, span),
            other => return Some(other),
        };
        if len != crate::ast::LEN_INFER {
            return Some(TypeExpr::Array { elem, len, span });
        }
        match Parser::literal_length(init) {
            Some(n) => Some(TypeExpr::Array { elem, len: n, span }),
            None => {
                self.dg.error_note(
                    span,
                    "the length '_' can only be taken from a literal",
                    "write the number out, or initialise with a text literal, an array literal or '[v; n]'",
                );
                self.recovering = false;
                self.sync_stmt();
                None
            }
        }
    }

    // ------------------------------------------------------- HOOK env
    //
    // **ROUND FIRN-ENV** — the two build time intrinsics. `env.rs` carries
    // the reasoning; what happens HERE is the whole of the translation:
    // `__env_or("FIRN_X", "d")` turns into exactly the node `"d"` (or the
    // value out of the environment) would have produced, and
    // `__env_has("FIRN_X")` into `true`/`false`. Nothing behind the parser
    // learns a new case, and the finished program never asks the
    // environment again.
    //
    // The self hosted compiler does the same thing at the same place
    // (`lib/firnc1/parser.fi::env_call`), in the same ORDER — the nodes
    // created here are counted, and `_fseg…` of an interpolation is named
    // after that count on both sides (tools/parser_compare.sh).
    fn env_call(&mut self, name: &str, args: &[Expr], sp: Span) -> Expr {
        let want = if name == crate::env::FN_OR { 2 } else { 1 };
        if args.len() != want {
            let call = if want == 2 {
                "__env_or(\"FIRN_X\", \"default\")"
            } else {
                "__env_has(\"FIRN_X\")"
            };
            self.dg.error_note(
                sp,
                format!(
                    "'{}' expects {} argument(s), found {}",
                    name,
                    want,
                    args.len()
                ),
                format!("call: {}", call),
            );
            return self.broken_expr(sp);
        }
        let raw = match Parser::literal_octets(&args[0]) {
            Some(b) => b,
            None => {
                self.dg.error_note(
                    args[0].span,
                    format!("the first argument of '{}' has to be a text literal", name),
                    "the name is read at build time; there is no expression yet that could \
compute it",
                );
                return self.broken_expr(sp);
            }
        };
        let vname = match String::from_utf8(raw) {
            Ok(s) => s,
            Err(_) => {
                self.dg.error(
                    args[0].span,
                    "the name of an environment variable has to be valid UTF-8".to_string(),
                );
                return self.broken_expr(sp);
            }
        };
        let found = match crate::env::lookup(&vname) {
            Ok(v) => v,
            Err(msg) => {
                self.dg.error(args[0].span, msg);
                return self.broken_expr(sp);
            }
        };
        if name == crate::env::FN_HAS {
            let set = found.is_some();
            crate::env::note_has(&vname, set);
            return self.mk(sp, ExprKind::Bool(set));
        }
        let (bytes, from_env) = match found {
            Some(v) => (v, true),
            None => match Parser::literal_octets(&args[1]) {
                Some(b) => (b, false),
                None => {
                    self.dg.error_note(
                        args[1].span,
                        format!("the second argument of '{}' has to be a text literal", name),
                        "it is the value the program gets when the variable is not set",
                    );
                    return self.broken_expr(sp);
                }
            },
        };
        crate::env::note(&vname, &bytes, from_env);
        self.text_from_octets(sp, &bytes)
    }

    /// The octets of a text literal — `None` for everything else,
    /// `u"…"` (WTF-16) included: a build time constant is octets.
    pub(crate) fn literal_octets(e: &Expr) -> Option<Vec<u8>> {
        let inner = match &e.kind {
            ExprKind::Text(false, inner) => inner,
            _ => return None,
        };
        let elems = match &inner.kind {
            ExprKind::ArrayLit(v) => v,
            _ => return None,
        };
        let mut out = Vec::with_capacity(elems.len());
        for el in elems {
            match &el.kind {
                ExprKind::Int(v) if (0..256).contains(v) => out.push(*v as u8),
                _ => return None,
            }
        }
        Some(out)
    }

    /// Builds the node a text literal of exactly these octets would be:
    /// the array literal of its octets inside an `ExprKind::Text`
    /// (round 70, `parser::primary`).
    pub(crate) fn text_from_octets(&mut self, sp: Span, bytes: &[u8]) -> Expr {
        let mut elems: Vec<Expr> = Vec::with_capacity(bytes.len());
        for b in bytes {
            elems.push(self.mk(sp, ExprKind::Int(*b as i128)));
        }
        let lit = self.mk(sp, ExprKind::ArrayLit(elems));
        self.mk(sp, ExprKind::Text(false, Box::new(lit)))
    }

    /// How many elements does this initializer have? `None` = not a literal.
    fn literal_length(e: &Expr) -> Option<u64> {
        match &e.kind {
            // A text literal carries its array literal of octets inside
            // (round 70); its length is the one that counts, including a
            // written `\0`.
            ExprKind::Text(_, inner) => Parser::literal_length(inner),
            ExprKind::ArrayLit(v) => Some(v.len() as u64),
            ExprKind::ArrayRepeat(_, n) => match &n.kind {
                ExprKind::Int(v) if *v >= 0 => Some(*v as u64),
                _ => None,
            },
            _ => None,
        }
    }

    /// r719 -- `if let Some(p) = e { .. } else { .. }` / `while let Some(p) = e { .. }`.
    /// Called with the current token at `let`. Parses `let Some(<pat>) = <expr>` and
    /// returns (hidden name `__opt#<line>_<col>`, the scrutinee, the pattern bindings
    /// reading `<hidden>.val`). `None` after an error (already reported).
    fn let_some_head(&mut self, start: Span) -> Option<(String, Expr, Vec<Stmt>)> {
        self.bump(); // 'let'
        let ok = matches!(self.kind(), TokKind::Ident(n) if n == "Some");
        if !ok {
            self.error_here("expected 'Some(..)' after 'if let' / 'while let'");
            self.recovering = false;
            self.sync_stmt();
            return None;
        }
        self.bump();
        if !self.expect(TokKind::LParen, "after 'Some' in a 'let' condition") {
            self.recovering = false;
            self.sync_stmt();
            return None;
        }
        let pat = match self.tuple_pattern() {
            Some(p) => p,
            None => {
                self.recovering = false;
                self.sync_stmt();
                return None;
            }
        };
        if !self.expect(TokKind::RParen, "after the pattern of 'Some(..)'") {
            self.recovering = false;
            self.sync_stmt();
            return None;
        }
        if !self.expect(TokKind::Assign, "after 'Some(..)' in a 'let' condition") {
            self.recovering = false;
            self.sync_stmt();
            return None;
        }
        let scrut = self.cond_expr();
        if self.recovering {
            self.recovering = false;
            if !self.at(&TokKind::LBrace) {
                self.sync_stmt();
                return None;
            }
        }
        let tmp = format!("__opt#{}_{}", start.line, start.col);
        let base = self.mk(start, ExprKind::Ident(tmp.clone()));
        let val = self.mk(start, ExprKind::Field(Box::new(base), "val".to_string(), start));
        let mut binds = Vec::new();
        self.bind_pat(&pat, val, &mut binds);
        Some((tmp, scrut, binds))
    }

    fn opt_has(&mut self, tmp: &str, start: Span) -> Expr {
        let base = self.mk(start, ExprKind::Ident(tmp.to_string()));
        self.mk(start, ExprKind::Field(Box::new(base), "has".to_string(), start))
    }

    fn if_stmt(&mut self) -> Stmt {
        let start = self.bump(); // 'if'
        if self.at(&TokKind::KwLet) {
            let (tmp, scrut, binds) = match self.let_some_head(start) {
                Some(x) => x,
                None => return Stmt::Error(start),
            };
            let mut then = self.block("after the condition of 'if let'");
            let mut stmts = binds;
            stmts.append(&mut then.stmts);
            then.stmts = stmts;
            let els = if self.at(&TokKind::KwElse) {
                self.bump();
                if self.at(&TokKind::KwIf) {
                    Some(Box::new(self.stmt_no_pre("an 'else if' condition")))
                } else {
                    Some(Box::new(Stmt::Block(self.block("after 'else'"))))
                }
            } else {
                None
            };
            let cond = self.opt_has(&tmp, start);
            let hidden = Stmt::Let { name: tmp, mutable: false, ty: None, init: scrut, span: start };
            let end = then.end;
            return Stmt::Block(Block {
                stmts: vec![hidden, Stmt::If { cond, then, els, span: start }],
                span: start,
                end,
            });
        }
        let cond = self.cond_expr();
        if self.recovering {
            self.recovering = false;
            if !self.at(&TokKind::LBrace) {
                self.sync_stmt();
                return Stmt::Error(start);
            }
        }
        let then = self.block("after the condition of 'if'");
        let els = if self.at(&TokKind::KwElse) {
            self.bump();
            if self.at(&TokKind::KwIf) {
                Some(Box::new(self.stmt_no_pre("an 'else if' condition")))
            } else {
                Some(Box::new(Stmt::Block(self.block("after 'else'"))))
            }
        } else {
            None
        };
        Stmt::If { cond, then, els, span: start }
    }

    fn while_stmt(&mut self) -> Stmt {
        let start = self.bump(); // 'while'
        if self.at(&TokKind::KwLet) {
            self.no_q += 1;
            let head = self.let_some_head(start);
            self.no_q -= 1;
            let (tmp, scrut, binds) = match head {
                Some(x) => x,
                None => return Stmt::Error(start),
            };
            self.loop_depth += 1;
            let mut body = self.block("after the condition of 'while let'");
            self.loop_depth -= 1;
            // while true { let tmp = e; if !tmp.has { break }; <binds>; <body> }
            let has = self.opt_has(&tmp, start);
            let not = self.mk(start, ExprKind::Unary(UnOp::Not, Box::new(has)));
            let brk = Block { stmts: vec![Stmt::Break(start)], span: start, end: start };
            let mut stmts = vec![
                Stmt::Let { name: tmp, mutable: false, ty: None, init: scrut, span: start },
                Stmt::If { cond: not, then: brk, els: None, span: start },
            ];
            stmts.extend(binds);
            stmts.append(&mut body.stmts);
            body.stmts = stmts;
            let t = self.mk(start, ExprKind::Bool(true));
            return Stmt::While { cond: t, body, span: start };
        }
        self.no_q += 1;
        let cond = self.cond_expr();
        self.no_q -= 1;
        if self.recovering {
            self.recovering = false;
            if !self.at(&TokKind::LBrace) {
                self.sync_stmt();
                return Stmt::Error(start);
            }
        }
        self.loop_depth += 1;
        let body = self.block("after the condition of 'while'");
        self.loop_depth -= 1;
        Stmt::While { cond, body, span: start }
    }

    /// r666 / r708 -- `for (a, b) in enumerate(v)`, `for (a, b) in zip(x, y)` and
    /// `for (a, b) in vec_of_tuples` (any pattern, nested tuples allowed, also
    /// `for (i, (a, b)) in enumerate(v)`); all desugar like `for x in vec`.
    fn for_pair(&mut self, start: Span, comp: bool) -> Stmt {
        let pat = match self.tuple_pattern() {
            Some(p) => p,
            None => {
                self.recovering = false;
                self.sync_stmt();
                return Stmt::Error(start);
            }
        };
        if !self.expect(TokKind::KwIn, "after the loop pattern") {
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        let src = self.cond_expr();
        if !comp && !self.at(&TokKind::LBrace) {
            self.error_here("expected '{' after 'for (a, b) in ...'");
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        self.comp_for_pair = comp;
        crate::foreach::build_pair(self, pat, src, start)
    }

    /// The body block of a `for` with a tuple pattern (called by `foreach`
    /// AFTER the hidden bindings took their `__tup#` numbers).
    pub(crate) fn for_pair_body(&mut self) -> Block {
        let comp = std::mem::take(&mut self.comp_for_pair);
        self.loop_depth += 1;
        let body = if comp { self.coll_clauses() } else { self.block("after 'for (a, b) in ...'") };
        self.loop_depth -= 1;
        body
    }

    /// Bind the pattern `pat` to the value `init` (r708): a name is one
    /// `let`, `_` nothing, a nested tuple a hidden `let __tup#k#n` plus its
    /// parts -- exactly the statements of `let (a, b) = init`.
    pub(crate) fn bind_pat(&mut self, pat: &TuplePat, init: Expr, out: &mut Vec<Stmt>) {
        match pat {
            TuplePat::Name(n, sp) => {
                out.push(Stmt::Let { name: n.clone(), mutable: false, ty: None, init, span: *sp })
            }
            TuplePat::Skip => {}
            TuplePat::Tuple(e, sp) => {
                let tmp = format!("__tup#{}#{}", self.tup_seq, e.len());
                self.tup_seq += 1;
                out.push(Stmt::Let { name: tmp.clone(), mutable: false, ty: None, init, span: *sp });
                self.tuple_bindings(pat, &tmp, false, out);
            }
        }
    }

    /// The `for` loop over a half-open, ascending range `start..end`.
    fn for_stmt(&mut self) -> Stmt {
        self.for_stmt_c(false)
    }

    /// `comp`: the loop is a clause of a comprehension (`collsugar.rs`): no `{` body
    /// follows, the body is the rest of the clauses.
    pub(crate) fn for_stmt_c(&mut self, comp: bool) -> Stmt {
        let start = self.bump(); // 'for'
        // r666: `for (i, x) in enumerate(v) { }` / `for (x, y) in zip(a, b) { }`
        if self.at(&TokKind::LParen) {
            return self.for_pair(start, comp);
        }
        let (name, name_span) = match self.ident("after 'for'") {
            Some(x) => x,
            None => {
                self.recovering = false;
                self.sync_stmt();
                return Stmt::Error(start);
            }
        };
        if !self.expect(TokKind::KwIn, "after the loop name") {
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        let from = self.cond_expr();
        // ROUND REF4: `for x in array { ... }` -- no `..`, the body follows.
        if (!comp && self.at(&TokKind::LBrace)) || (comp && !self.at(&TokKind::DotDot)) {
            self.loop_depth += 1;
            let body = if comp { self.coll_clauses() } else { self.block("after 'for ... in array'") };
            self.loop_depth -= 1;
            return crate::foreach::build(self, name, name_span, from, body, start);
        }
        if !self.expect(TokKind::DotDot, "between start and end of the range") {
            self.recovering = false;
            self.sync_stmt();
            return Stmt::Error(start);
        }
        // ROUND REF2: `start..=end` -- the `=` must follow the `..` directly.
        let inclusive = self.take_range_eq();
        let to = self.cond_expr();
        if self.recovering {
            self.recovering = false;
            if comp || !self.at(&TokKind::LBrace) {
                self.sync_stmt();
                return Stmt::Error(start);
            }
        }
        self.loop_depth += 1;
        let body = if comp { self.coll_clauses() } else { self.block("after the range of 'for'") };
        self.loop_depth -= 1;
        Stmt::For { name, start: from, end: to, body, inclusive, name_span, span: start }
    }

    /// `break` / `continue`
    fn jump_stmt(&mut self) -> Stmt {
        let is_break = self.at(&TokKind::KwBreak);
        let word = if is_break { "break" } else { "continue" };
        let sp = self.bump();
        if self.loop_depth == 0 {
            self.dg
                .error(sp, format!("'{}' is outside a loop", word));
            self.recovering = true;
        }
        self.end_stmt();
        if is_break {
            Stmt::Break(sp)
        } else {
            Stmt::Continue(sp)
        }
    }

    fn return_stmt(&mut self) -> Stmt {
        let start = self.bump(); // 'return'
        let has_value = !(self.at(&TokKind::Semi)
            || self.at(&TokKind::RBrace)
            || self.at_eof()
            || self.at_line_start());
        // wf-py: `return [..]` / `return {..}` in a function declared `-> Vec[T]` / `Dict[V]`
        if has_value {
            if let Some(rt) = self.cur_ret.clone() {
                let dest = crate::collsugar::CollDest::Return { span: start };
                if let Some(s) = self.coll_init(&rt, dest) {
                    return s;
                }
            }
        }
        let value = if has_value {
            let e = self.expr();
            Some(e)
        } else {
            None
        };
        let broken = self.recovering;
        let sp = match &value {
            Some(e) => Parser::join(start, e.span),
            None => start,
        };
        self.end_stmt();
        if broken {
            Stmt::Error(start)
        } else {
            Stmt::Return { value, span: sp }
        }
    }

    // ------------------------------------------------------------------- Items

    pub(crate) fn params(&mut self) -> Vec<Param> {
        let mut out: Vec<Param> = Vec::new();
        let mut seen_default = false;
        loop {
            if self.at(&TokKind::RParen) || self.at_eof() {
                break;
            }
            let before = self.pos;
            let (name, sp) = if self.at(&TokKind::LParen) {
                // HOOK tuples: `(a, b): (A, B)` (tuple_sugar.rs)
                match crate::tuple_sugar::param(self) {
                    Some((sp, pattern)) => {
                        let name = pattern.0.clone();
                        self.param_pats.push(pattern);
                        (name, sp)
                    }
                    None => break,
                }
            } else {
                match self.ident("for a parameter") {
                    Some(x) => x,
                    None => break,
                }
            };
            if !self.expect(TokKind::Colon, "after the parameter name") {
                break;
            }
            // ROUND REF: `x: &T` / `x: inout T` (plain functions only).
            let mut ref_kind: Option<bool> = None;
            if self.allow_ref_params {
                if self.at(&TokKind::Amp) {
                    self.bump();
                    ref_kind = Some(false);
                } else if matches!(self.kind(), TokKind::Ident(n) if n == "inout")
                    && (self.next_starts_type()
                        // ROUND TUPLES: `x: inout (A, B)` -- after the colon a
                        // type is coming, so a `(` is a tuple type
                        || matches!(self.toks.get(self.pos + 1).map(|t| &t.kind), Some(TokKind::LParen)))
                {
                    self.bump();
                    ref_kind = Some(true);
                }
            }
            let ty = match self.parse_type() {
                Some(t) => t,
                None => break,
            };
            let ty = match ref_kind {
                None => ty,
                Some(inout) => {
                    let (array, scalar) = crate::refparam::classify(&ty);
                    self.ref_params.push(crate::refparam::RefParam {
                        name: name.clone(),
                        inout,
                        array,
                        scalar,
                    });
                    let span = ty.span();
                    TypeExpr::Ptr { mutable: inout, inner: Box::new(ty), span }
                }
            };
            let refk = match ref_kind {
                None => 0,
                Some(true) => 2,
                Some(false) => 1,
            };
            // r664: `= <const-expr>` makes the parameter optional.
            let mut default: Option<Expr> = None;
            if self.at(&TokKind::Assign) {
                let eq = self.span();
                self.bump();
                if !self.allow_defaults {
                    self.dg.error(
                        eq,
                        "default values are only allowed on plain functions, templates and methods (not on extern fn, `impl I for T` methods, closures or function types)",
                    );
                } else if refk != 0 {
                    self.dg.error(eq, "a reference parameter cannot have a default value");
                }
                default = Some(self.nested_expr());
            }
            if default.is_some() {
                seen_default = true;
            } else if seen_default {
                self.dg.error_note(
                    sp,
                    format!("required parameter '{}' cannot follow an optional one", name),
                    "give it a default value too, or move it before the optional parameters",
                );
            }
            out.push(Param { name, ty, span: sp, refk, default, lent_pointer: false });
            if !self.eat(&TokKind::Comma) {
                break;
            }
            if self.pos == before {
                self.bump();
            }
        }
        out
    }

    pub(crate) fn at_async_fn(&self) -> bool {
        matches!(self.kind(), TokKind::Ident(w) if w == "async")
            && matches!(self.toks.get(self.pos + 1).map(|t| &t.kind), Some(TokKind::KwFn))
    }

    pub(crate) fn at_unsafe_fn(&self) -> bool {
        matches!(self.kind(), TokKind::Ident(w) if w == "unsafe")
            && matches!(self.toks.get(self.pos + 1).map(|t| &t.kind), Some(TokKind::KwFn))
    }

    pub(crate) fn at_const_fn(&self) -> bool {
        self.at(&TokKind::KwConst)
            && matches!(self.toks.get(self.pos + 1).map(|t| &t.kind), Some(TokKind::KwFn))
    }

    pub(crate) fn fn_decl(&mut self, prog: &mut Program) {
        let is_const = self.at_const_fn();
        if is_const {
            self.bump();
        }
        let is_async = self.at_async_fn();
        if is_async {
            self.bump();
        }
        let is_unsafe = matches!(self.kind(), TokKind::Ident(w) if w == "unsafe");
        if is_unsafe {
            self.bump();
        }
        let start = self.span();
        let is_extern = self.at(&TokKind::KwExtern);
        if is_extern {
            self.bump();
        }
        if !self.expect(TokKind::KwFn, "at the start of a function declaration") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        let name = match self.ident("after 'fn'") {
            Some((n, _)) => n,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if !self.expect(TokKind::LParen, "after the function name") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        self.allow_defaults = !is_extern;
        let (params, ref_params) = self.params_ref();
        self.allow_defaults = false;
        self.close(TokKind::RParen, "after the parameter list");
        self.recovering = false;
        let ret = if self.eat(&TokKind::Arrow) {
            match self.parse_type() {
                Some(t) => Some(t),
                None => {
                    self.recovering = false;
                    self.sync_item();
                    return;
                }
            }
        } else {
            None
        };
        let mut attrs = std::mem::take(&mut self.pending_attrs);
        if is_async {
            attrs.push(Attr { name: crate::asyncfn::MARKER.to_string(), args: Vec::new(), span: start });
        }
        // **Round 75** — `extern fn` (SPEC §14.5): a declaration WITHOUT a
        // body, closed with ';' instead of a block. The link name comes
        // from `#[link_name(c_symbol)]` if present, otherwise the bare
        // Firn name (no `_F0.` mangling — `modules::symbol`).
        if is_extern {
            if self.at(&TokKind::LBrace) {
                self.error_here(
                    "'extern fn' has no body; end the declaration with ';' instead of '{'"
                        .to_string(),
                );
                self.recovering = false;
                self.sync_item();
                return;
            }
            if !self.expect(TokKind::Semi, "after an 'extern fn' declaration") {
                self.recovering = false;
                self.sync_item();
                return;
            }
            self.recovering = false;
            let link_name = attrs.iter().find(|a| a.name == "link_name")
                .and_then(|a| a.args.first().cloned());
            let body = Block { stmts: Vec::new(), span: start, end: start };
            prog.funcs.push(FnDecl {
                name,
                params,
                ret,
                body,
                span: start,
                attrs,
                extern_info: Some(ExternInfo { link_name }), is_const: false,
            });
            return;
        }
        if !self.at(&TokKind::LBrace) {
            self.error_here(format!(
                "expected '{{' at the start of the function body, found '{}'",
                self.kind().text()
            ));
            self.recovering = false;
            self.sync_item();
            return;
        }
        let saved_ret = std::mem::replace(&mut self.cur_ret, ret.clone());
        let mut body = self.block("at the start of the function body");
        if is_unsafe {
            crate::unsafety::mark(body.span);
        }
        self.cur_ret = saved_ret;
        self.recovering = false;
        self.finish_body(&ref_params, &mut body);
        prog.funcs.push(FnDecl { name, params, ret, body, span: start, attrs, extern_info: None, is_const });
    }

    fn struct_decl(&mut self, prog: &mut Program) {
        let start = self.bump(); // 'struct'
        let name = match self.ident("after 'struct'") {
            Some((n, _)) => n,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if !self.expect(TokKind::LBrace, "after the struct name") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        let mut fields = Vec::new();
        loop {
            if self.at(&TokKind::RBrace) || self.at_eof() {
                break;
            }
            let before = self.pos;
            let private = crate::privacy::eat(self);
            let (fname, fspan) = match self.ident("for a struct field") {
                Some(x) => x,
                None => break,
            };
            if !self.expect(TokKind::Colon, "after the field name") {
                break;
            }
            let ty = match self.parse_type() {
                Some(t) => t,
                None => break,
            };
            if private {
                crate::privacy::declare(fspan);
            }
            fields.push((fname, ty, fspan));
            self.eat(&TokKind::Comma);
            if self.pos == before {
                self.bump();
            }
        }
        if !self.close(TokKind::RBrace, "at the end of the struct declaration") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        self.recovering = false;
        let attrs = std::mem::take(&mut self.pending_attrs);
        prog.structs.push(StructDecl { name, fields, span: start, attrs });
    }

    fn const_decl(&mut self, prog: &mut Program) {
        let start = self.bump(); // 'const'
        let name = match self.ident("after 'const'") {
            Some((n, _)) => n,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if !self.expect(TokKind::Colon, "after the name of a constant") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        let ty = match self.parse_type() {
            Some(t) => t,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if !self.expect(TokKind::Assign, "after the type of a constant") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        let value = self.expr();
        let broken = self.recovering;
        self.end_stmt();
        self.recovering = false;
        if !broken {
            prog.consts.push(ConstDecl { name, ty, value, span: start });
        }
    }

    /// **ROUND 89** — `static NAME: T = value` / `static mut NAME: T = value`
    /// (SPEC §14.1.statics). Same shape as `const_decl` right above, with
    /// exactly one extra token; the difference is not in the syntax but in
    /// what the back end does with it (a place in `.bss`/`.data`/`.rodata`
    /// instead of a number folded into every use site).
    fn static_decl(&mut self, prog: &mut Program) {
        let start = self.bump(); // 'static'
        let mutable = self.eat(&TokKind::KwMut);
        let name = match self.ident("after 'static'") {
            Some((n, _)) => n,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if !self.expect(TokKind::Colon, "after the name of a global variable") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        let ty = match self.parse_type() {
            Some(t) => t,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if !self.expect(TokKind::Assign, "after the type of a global variable") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        let value = self.expr();
        let broken = self.recovering;
        self.end_stmt();
        self.recovering = false;
        if !broken {
            prog.statics.push(crate::ast::StaticDecl {
                name,
                ty,
                value,
                mutable,
                span: start,
            });
        }
    }

    /// `import path.module` or `import path.module as name`
    fn import_decl(&mut self, prog: &mut Program) {
        let start = self.bump(); // 'import'
        let mut path: Vec<String> = Vec::new();
        loop {
            match self.ident("in a module path after 'import'") {
                Some((n, _)) => path.push(n),
                None => {
                    self.recovering = false;
                    self.sync_item();
                    return;
                }
            }
            if !self.eat(&TokKind::Dot) {
                break;
            }
        }
        // `import http.server as http`: the module is reached under a name
        // of the program's choosing. Without `as` the name is the last part
        // of the path, as it always was. The renamer (modules.rs) maps the
        // alias to the module name of the target file, so nothing else
        // changes.
        let mut chosen: Option<String> = None;
        if self.eat(&TokKind::KwAs) {
            match self.ident("as the module alias after 'as'") {
                Some((n, _)) => chosen = Some(n),
                None => {
                    self.recovering = false;
                    self.sync_item();
                    return;
                }
            }
        }
        let alias = match chosen.or_else(|| path.last().cloned()) {
            Some(a) => a,
            None => {
                self.recovering = false;
                self.sync_item();
                return;
            }
        };
        if prog.imports.iter().any(|i| i.alias == alias) {
            self.dg
                .error(start, format!("module '{}' is imported more than once", alias));
        }
        self.modules.insert(alias.clone());
        prog.imports.push(ImportDecl { path, alias, span: start });
        self.end_stmt();
        self.recovering = false;
    }

    /// `export { a, b }`
    fn export_decl(&mut self, prog: &mut Program) {
        self.bump(); // 'export'
        if !self.expect(TokKind::LBrace, "after 'export'") {
            self.recovering = false;
            self.sync_item();
            return;
        }
        loop {
            if self.at(&TokKind::RBrace) || self.at_eof() {
                break;
            }
            let before = self.pos;
            match self.ident("in the export list") {
                Some((n, sp)) => prog.exports.push((n, sp)),
                None => break,
            }
            if !self.eat(&TokKind::Comma) {
                break;
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.close(TokKind::RBrace, "at the end of the export list");
        self.recovering = false;
    }

    fn profile_decl(&mut self, prog: &mut Program) {
        let start = self.bump(); // 'profile'
        match self.ident("after 'profile'") {
            Some((n, _)) => {
                if prog.profile.is_some() {
                    self.dg.error(start, "more than one 'profile' declaration");
                } else {
                    prog.profile = Some((n, start));
                }
                self.end_stmt();
            }
            None => {
                self.recovering = false;
                self.sync_item();
            }
        }
        self.recovering = false;
    }

    /// `#[attr]` or `#[attr(arg, ...)]`, as often as you like one after another.
    ///
    /// The parser checks the form here ONLY. Whether the name exists, where it
    /// belongs and whether it does anything at stage 0 is decided by `sema.rs`
    /// per the register in `attrs.rs` — with line, column and a suggestion.
    fn attributes(&mut self) -> Vec<Attr> {
        let mut out = Vec::new();
        while self.at(&TokKind::Hash) {
            let start = self.bump(); // '#'
            if !self.expect(TokKind::LBracket, "after '#'") {
                self.recovering = false;
                self.sync_item();
                return out;
            }
            let name = match self.ident("as attribute name after '#['") {
                Some((n, _)) => n,
                None => {
                    self.recovering = false;
                    self.sync_item();
                    return out;
                }
            };
            let mut args = Vec::new();
            if self.eat(&TokKind::LParen) {
                loop {
                    if self.at(&TokKind::RParen) || self.at_eof() {
                        break;
                    }
                    match self.kind() {
                        TokKind::Ident(t) => {
                            args.push(t.clone());
                            self.bump();
                        }
                        TokKind::Int(v) => {
                            args.push(v.to_string());
                            self.bump();
                        }
                        other => {
                            let msg = format!(
                                "expected a name or a number as attribute argument, found '{}'",
                                other.text()
                            );
                            self.error_here(msg);
                            self.recovering = false;
                            self.sync_item();
                            return out;
                        }
                    }
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                }
                if !self.expect(TokKind::RParen, "after the attribute arguments") {
                    self.recovering = false;
                    self.sync_item();
                    return out;
                }
            }
            if !self.expect(TokKind::RBracket, "after the attribute") {
                self.recovering = false;
                self.sync_item();
                return out;
            }
            out.push(Attr { name, args, span: start });
        }
        out
    }

    fn program(&mut self) -> Program {
        let mut prog = Program::default();
        // HOOK alias: find and read the `type X = T` declarations of this
        // file up front, so the order of the declarations does not matter
        // (alias.rs).
        crate::alias::hook_begin(self);
        loop {
            while self.eat(&TokKind::Semi) {}
            if self.at_eof() {
                break;
            }
            if self.dg.is_full() {
                break;
            }
            let before = self.pos;
            // Attributes belong to the next declaration (attrs.rs).
            if self.at(&TokKind::Hash) {
                self.pending_attrs = self.attributes();
                while self.eat(&TokKind::Semi) {}
                if self.at_eof() {
                    if !self.pending_attrs.is_empty() {
                        let sp = self.pending_attrs[0].span;
                        self.dg.error(sp, "attribute without a declaration after it".to_string());
                    }
                    break;
                }
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            // HOOK alias: `type X = T` (alias.rs) -- read already, skipped here
            if crate::alias::hook_item(self) {
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            // HOOK fehlerunionen: `error` declaration (errors.rs)
            if crate::errors::hook_item(self) {
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            // HOOK gc: `gc class C { … }` (gc.rs, SPEC 3.5.1)
            if crate::gc::hook_item(self) {
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            // HOOK iface: `interface I { fn … }` (iface.rs, round 46)
            if crate::iface::hook_item(self) {
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            // HOOK impl: `impl T { fn … }`, `impl I for T { fn … }`
            // (impls.rs, round 45; the interface form round 46)
            if crate::impls::hook_item(self, &mut prog) {
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            // HOOK types: enum declaration and generic templates (sema_match.rs)
            if crate::sema_match::hook_item(self) {
                if self.pos == before {
                    self.bump();
                }
                continue;
            }
            match self.kind() {
                TokKind::KwComptime => {
                    let start = self.bump();
                    let b = self.block("after 'comptime'");
                    let sp = Parser::join(start, b.span);
                    prog.comptime_blocks.push((b, sp));
                }
                TokKind::KwFn | TokKind::KwExtern => self.fn_decl(&mut prog),
                _ if self.at_unsafe_fn() || self.at_async_fn() => self.fn_decl(&mut prog),
                TokKind::KwStruct => self.struct_decl(&mut prog),
                TokKind::KwConst if self.at_const_fn() => self.fn_decl(&mut prog),
                TokKind::KwConst => self.const_decl(&mut prog),
                TokKind::KwStatic => self.static_decl(&mut prog),
                TokKind::KwProfile => self.profile_decl(&mut prog),
                TokKind::KwImport => self.import_decl(&mut prog),
                TokKind::KwExport => self.export_decl(&mut prog),
                other => {
                    let msg = format!(
                        "expected 'fn', 'struct', 'const', 'static', 'comptime', 'import', 'export' or 'profile' at top level, found '{}'",
                        other.text()
                    );
                    self.error_here(msg);
                    self.recovering = false;
                    self.sync_item();
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
        prog.expr_count = self.next_id;
        prog
    }
}

pub fn parse(toks: &[Token], dg: &mut Diags) -> Program {
    reset_hooks();
    crate::arraylen::prescan(0, "", &std::rc::Rc::new(toks.to_vec()));
    parse_module(toks, dg, 0, 0)
}

/// Resets the registrations of the neighbouring modules for ONE compilation.
/// With several files `modules.rs` calls that exactly once — otherwise every
/// file would lose the enums of the previous one.
pub fn reset_hooks() {
    crate::arraylen::reset();
    // HOOK types: reset the registrations of this compilation (sema_match.rs)
    crate::sema_match::hook_reset();
    // HOOK alias: the type aliases of this compilation (alias.rs)
    crate::alias::hook_reset();
    // HOOK fehlerunionen: the same for error sets/error unions (errors.rs)
    crate::errors::hook_reset();
    // HOOK sizeof: empty the size table of this compilation (sizeof.rs)
    crate::sizeof::hook_reset();
    // HOOK gc: the same for the gc classes (gc.rs)
    crate::gc::hook_reset();
    crate::lazy_methods::hook_reset();
    crate::closure_escape::hook_reset();
    // HOOK iface: the same for interfaces and their implementations (iface.rs)
    crate::iface::hook_reset();
    crate::fnval::hook_reset();
    crate::foreach::slice_reset();
    crate::fnval::closure_reset();
    // HOOK str: the builtin type of round 70 (strtype.rs)
    crate::strtype::hook_reset();
}

/// Like `parse`, but for a file of the source map: `file` is its number,
/// `base_id` the first `ExprId` still free. Afterwards `Program::expr_count`
/// is the first free id behind this file (absolute) — that is how
/// `modules.rs` lines the files up without overlap.
impl<'a> Parser<'a> {
    /// `f"..."` — the string interpolation (round 39).
    ///
    /// The parser splits the body AT COMPILE TIME into a chain of calls on
    /// the Fmt builder from `std.io` — no varargs, no parsing at run time.
    /// `f"x = {x}!"` becomes:
    ///
    /// ```text
    /// io.fmt_text(io.fmt_number(io.fmt_text(io.fmt_new(), &_fseg0[0], 6),
    ///                           (x) as i64),
    ///             &_fseg1[0], 1)
    /// ```
    ///
    /// The text segments cannot be addressed flatly (a bare array literal has
    /// no derivable type at this place) — they are hoisted as hidden
    /// `let _fseg<N>: [u8; N]` in front of the surrounding statement (`block`
    /// empties `self.hoist`). The calls go through the reserved alias
    /// `__std_io` (`module_names.rs`), so a user module named `io` cannot
    /// capture them; the program still has to load `std.io`.
    fn interpolation(&mut self, sp: Span, raw: &str) -> Expr {
        if self.interp_depth > 0 {
            self.dg.error(
                sp,
                "nested interpolation: an f\"...\" inside the expression of an f\"...\" is not yet".to_string(),
            );
            return self.broken_expr(sp);
        }
        let chars: Vec<char> = raw.chars().collect();
        let mut chain = self.mk(sp, ExprKind::Call(crate::module_names::std_io_call("fmt_new"), Vec::new(), sp));
        let mut i: usize = 0;
        let mut text_of: usize = 0;
        let mut broken = false;
        while i < chars.len() {
            let c = chars[i];
            // r664: `{{` and `}}` are literal braces. Close the text segment
            // right after the FIRST brace and skip the second.
            if (c == '{' || c == '}') && chars.get(i + 1) == Some(&c) {
                chain = self.interp_text(chain, sp, &chars[text_of..i + 1], text_of);
                i += 2;
                text_of = i;
                continue;
            }
            if c == '}' {
                self.dg.error(
                    sp,
                    "unbalanced brace in an interpolation: '}' without '{'".to_string(),
                );
                broken = true;
                break;
            }
            if c == '\\' {
                // The escape belongs to the text segment — the bracket scan
                // must not misread a \" as the end of the literal (the quotes
                // are already gone here); '{')}' does not appear escaped
                // in the core version (docs/ROUND39.md).
                i += 2;
                continue;
            }
            if c != '{' {
                i += 1;
                continue;
            }
            // Close the text segment in front of the bracket.
            if i > text_of {
                chain = self.interp_text(chain, sp, &chars[text_of..i], text_of);
            }
            // Look for the closing '}'. A '{' is an error in the expression;
            // in the format spec (after the first `:`) one level of nested
            // fields `{w}` / `{p}` is allowed.
            let mut j = i + 1;
            let mut too = false;
            let mut depth: i32 = 0;
            let mut in_spec = false;
            let mut nest = false;
            while j < chars.len() {
                // r664: a nested text literal inside the expression is
                // skipped as a whole (it may hold braces).
                if chars[j] == '"' {
                    j += 1;
                    while j < chars.len() && chars[j] != '"' {
                        if chars[j] == '\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                    j += 1;
                    continue;
                }
                if !in_spec {
                    if chars[j] == '(' || chars[j] == '[' {
                        depth += 1;
                    } else if chars[j] == ')' || chars[j] == ']' {
                        depth -= 1;
                    } else if chars[j] == ':' && depth == 0 {
                        if chars.get(j + 1) == Some(&':') {
                            j += 2;
                            continue;
                        }
                        in_spec = true;
                    }
                }
                if chars[j] == '{' {
                    if in_spec && !nest {
                        nest = true;
                        j += 1;
                        continue;
                    }
                    self.dg.error(
                        sp,
                        "unbalanced brace in an interpolation: '{' inside the expression".to_string(),
                    );
                    broken = true;
                    break;
                }
                if chars[j] == '}' {
                    if nest {
                        nest = false;
                        j += 1;
                        continue;
                    }
                    too = true;
                    break;
                }
                j += 1;
            }
            if broken {
                break;
            }
            if !too {
                self.dg.error(
                    sp,
                    "unbalanced brace in an interpolation: '{' without '}'".to_string(),
                );
                broken = true;
                break;
            }
            chain = self.interp_expr(chain, sp, &chars[i + 1..j], i + 1);
            i = j + 1;
            text_of = i;
        }
        if !broken && text_of < chars.len() {
            chain = self.interp_text(chain, sp, &chars[text_of..], text_of);
        }
        chain
    }

    /// One text segment: decode it, register it as a hidden `let _fseg<N>`
    /// and append `io.fmt_text(chain, &name[0] as u64, N)` to the chain.
    fn interp_text(&mut self, chain: Expr, sp: Span, raw: &[char], of: usize) -> Expr {
        let bytes = match crate::strings::decode_literal(crate::strings::LitKind::Str, raw) {
            Ok(crate::strings::LitValue::Octets(v)) => v,
            Ok(_) => Vec::new(),
            Err(e) => {
                self.dg.error(
                    self.spanned(sp.line, sp.col + 2 + of as u32 + e.off, 1),
                    format!("in a text segment of an interpolation: {}", e.msg),
                );
                return chain;
            }
        };
        if bytes.is_empty() {
            return chain;
        }
        let n = bytes.len();
        let name = format!("_fseg{}", self.next_id);
        let elems: Vec<Expr> = bytes
            .iter()
            .map(|b| self.mk(sp, ExprKind::Int(*b as i128)))
            .collect();
        let init = self.mk(sp, ExprKind::ArrayLit(elems));
        self.hoist.push(Stmt::Let {
            name: name.clone(),
            mutable: false,
            ty: Some(TypeExpr::Array {
                elem: Box::new(TypeExpr::Named("u8".to_string(), sp)),
                len: n as u64,
                span: sp,
            }),
            init,
            span: sp,
        });
        let ident = self.mk(sp, ExprKind::Ident(name));
        let null = self.mk(sp, ExprKind::Int(0));
        let idx = self.mk(sp, ExprKind::Index(Box::new(ident), Box::new(null)));
        let addr = self.mk(sp, ExprKind::Unary(UnOp::AddrOf, Box::new(idx)));
        let ptr = self.mk(
            sp,
            ExprKind::Cast(Box::new(addr), crate::unsafety::generated_type("u64")),
        );
        let len = self.mk(sp, ExprKind::Int(n as i128));
        self.mk(
            sp,
            ExprKind::Call(crate::module_names::std_io_call("fmt_text"), vec![chain, ptr, len], sp),
        )
    }

    /// One expression segment: lex the fragment again with padded positions,
    /// parse ONE expression out of it and append it to the chain as
    /// `io.fmt_number(chain, (expression) as i64)`.
    fn interp_expr(&mut self, chain: Expr, sp: Span, raw_all: &[char], of: usize) -> Expr {
        // r665: `{expr:spec}` -- split at the first `:` outside brackets,
        // quotes and `::`; the spec becomes ONE packed u64 literal.
        // r699: `{x:{w}.{p}f}` -- nested width / precision fields are
        // expressions merged at run time by `io.spec_dyn(spec, w, p)`.
        let mut raw: &[char] = raw_all;
        let mut spec: Option<u64> = None;
        let mut wf: Option<(usize, usize)> = None;
        let mut pf: Option<(usize, usize)> = None;
        if let Some(c) = crate::fmtspec::split_colon(raw_all) {
            raw = &raw_all[..c];
            match crate::fmtspec::parse_spec(&raw_all[c + 1..]) {
                Ok(v) => {
                    spec = Some(v.packed);
                    wf = v.width_field.map(|(a, b)| (a + c + 1, b + c + 1));
                    pf = v.prec_field.map(|(a, b)| (a + c + 1, b + c + 1));
                }
                Err(m) => {
                    self.dg.error(sp, format!("in a format spec of an interpolation: {}", m));
                    return chain;
                }
            }
        }
        // r708: `{x!r}` / `{x!s}` (+ optional spec): `!r` is the type octet 'r' of the spec.
        let (raw, conv) = crate::fmtspec::split_conv(raw);
        if conv == 'r' {
            let base = spec.unwrap_or(32);
            let ty = (base >> 48) & 255;
            if ty != 0 && ty != 's' as u64 {
                self.dg.error(sp, "after `!r` a format spec takes no type but `s`".to_string());
                return chain;
            }
            spec = Some((base & !(255u64 << 48)) | (crate::fmtspec::REPR_TY << 48));
        }
        let expr = self.interp_sub(sp, raw, of);
        match expr {
            // ROUND 70 — NO `as i64` any more. Which builder step is right
            // depends on the TYPE of the expression, and only the type check
            // knows that. `io.fmt_value` is the placeholder the type check
            // and the lowering both resolve — out of the same material
            // (`strtype`/`sema::call`/`lower::lower_call`), so that they
            // cannot drift apart.
            Some(e) => match spec {
                None => self.mk(
                    sp,
                    ExprKind::Call(crate::module_names::std_io_call("fmt_value"), vec![chain, e], sp),
                ),
                Some(v) => {
                    let mut lit = self.mk(sp, ExprKind::Int(v as i128));
                    if wf.is_some() || pf.is_some() {
                        let mut args = vec![lit];
                        for (field, none) in [(wf, 0i128), (pf, 99999i128)] {
                            match field {
                                Some((a, b)) => {
                                    let fe = match self.interp_sub(sp, &raw_all[a..b], of + a) {
                                        Some(x) => x,
                                        None => return chain,
                                    };
                                    let ty = TypeExpr::Named("i64".to_string(), sp);
                                    args.push(self.mk(sp, ExprKind::Cast(Box::new(fe), ty)));
                                }
                                None => args.push(self.mk(sp, ExprKind::Int(none))),
                            }
                        }
                        lit = self.mk(sp, ExprKind::Call(crate::module_names::std_io_call("spec_dyn"), args, sp));
                    }
                    self.mk(
                        sp,
                        ExprKind::Call(crate::module_names::std_io_call("fmt_spec"), vec![chain, e, lit], sp),
                    )
                }
            },
            None => chain,
        }
    }

    /// Lex and parse ONE expression out of a fragment of an interpolation.
    fn interp_sub(&mut self, sp: Span, raw: &[char], of: usize) -> Option<Expr> {
        // The positions are right when the fragment stands at its real place:
        // pad lines and columns beforehand (strings are single line, so ONE
        // line suffices).
        let mut source = String::new();
        for _ in 1..sp.line {
            source.push('\n');
        }
        for _ in 0..sp.col + 1 + of as u32 {
            source.push(' ');
        }
        source.extend(raw.iter());
        let toks = crate::lexer::lex_fragment(&source, self.file, self.dg);
        in_expr(&toks, self.dg, self.file, &self.modules, &self.local_fns, &mut self.next_id)
    }

    /// Help for the error message above: a span built from single parts.
    fn spanned(&self, line: u32, col: u32, len: u32) -> Span {
        Span { line, col, len, file: self.file }
    }
}

/// Parses exactly ONE expression out of an interpolation segment.
///
/// The sub-parser shares diagnostics and module knowledge with the calling
/// parser; the `ExprId`s carry on seamlessly through `next_id`.
/// `interp_depth = 1` bars nesting: an `f"..."` in the fragment becomes a
/// clean error rather than silent hoist leaks.
fn in_expr(
    toks: &[Token],
    dg: &mut Diags,
    file: u32,
    modules: &HashSet<String>,
    local_fns: &crate::localfn::LocalFns,
    next_id: &mut u32,
) -> Option<Expr> {
    let mut p = Parser {
        toks,
        pos: 0,
        dg,
        next_id: *next_id,
        depth: 1,
        recovering: false,
        no_struct_lit: false,
        paren_depth: 0,
        file,
        modules: modules.clone(),
        loop_depth: 0,
        pending_attrs: Vec::new(),
        hoist: Vec::new(),
        after: Vec::new(),
        tup_seq: 0,
        local_fns: local_fns.names_only(),
            param_pats: Vec::new(),
        qpend: Vec::new(),
        comp_leaf: None,
        comp_for_pair: false,
        pre: Vec::new(),
        no_q: 0,
        stmt_depth: 0,
        arm_depth: 0,
        cur_ret: None,
        interp_depth: 1,
        allow_ref_params: false,
        allow_defaults: false,
        ref_params: Vec::new(),
        infer_len_ok: false,
    };
    let e = p.nested_expr();
    *next_id = p.next_id;
    if p.dg.count() > 0 {
        return None;
    }
    if !p.at_eof() {
        p.error_here("expected exactly one expression in an interpolation");
        return None;
    }
    Some(e)
}

/// **ROUND 70** - which arithmetic operator does this compound assignment
/// carry? `None` for every other token.
///
/// The table is the whole definition: `x op= e` is exactly `x = x op e`,
/// with the same type rules and the same overflow behaviour, because both
/// end up in the very same check (`sema::binop_type`) and in the very same
/// FIR operation.
fn compound_op(k: &TokKind) -> Option<BinOp> {
    Some(match k {
        TokKind::PlusEq => BinOp::Add,
        TokKind::MinusEq => BinOp::Sub,
        TokKind::StarEq => BinOp::Mul,
        TokKind::SlashEq => BinOp::Div,
        TokKind::PercentEq => BinOp::Rem,
        TokKind::AmpEq => BinOp::And,
        TokKind::PipeEq => BinOp::Or,
        TokKind::CaretEq => BinOp::Xor,
        TokKind::ShlEq => BinOp::Shl,
        TokKind::ShrEq => BinOp::Shr,
        _ => return None,
    })
}

pub fn parse_module(toks: &[Token], dg: &mut Diags, file: u32, base_id: u32) -> Program {
    crate::sema_generic::hook_prescan(toks);
    let mut p = Parser::new(toks, dg, file, base_id);
    let mut prog = p.program();
    crate::localfn::drain(&mut p, &mut prog);
    crate::asyncfn::expand(&mut prog, p.dg);
    if !p.hoist.is_empty() {
        // f"..." at ITEM level (say in a `const`): there is no
        // statement in front of which the text segments could be hoisted.
        p.dg.error(
            Span::none(),
            "interpolation f\"...\" outside a statement (for example in a const) cannot be expressed".to_string(),
        );
    }
    prog
}

/// The expression that starts at token `at` (`arraylen.rs`: the value of a
/// constant, read before or after its declaration is parsed).
pub(crate) fn expr_at(toks: &[Token], at: usize, file: u32, dg: &mut Diags) -> Expr {
    let mut p = Parser::new(toks, dg, file, 0);
    p.pos = at;
    p.expr()
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Token], dg: &'a mut Diags, file: u32, base_id: u32) -> Parser<'a> {
        Parser {
            toks,
            pos: 0,
            dg,
            next_id: base_id,
            depth: 0,
            recovering: false,
            no_struct_lit: false,
            paren_depth: 0,
            file,
            modules: HashSet::default(),
            loop_depth: 0,
            pending_attrs: Vec::new(),
            hoist: Vec::new(),
            after: Vec::new(),
            tup_seq: 0,
            local_fns: Default::default(),
            param_pats: Vec::new(),
            qpend: Vec::new(),
            comp_leaf: None,
            comp_for_pair: false,
            pre: Vec::new(),
            no_q: 0,
            stmt_depth: 0,
            arm_depth: 0,
            cur_ret: None,
            interp_depth: 0,
            allow_ref_params: false,
            allow_defaults: false,
            ref_params: Vec::new(),
            infer_len_ok: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn parse_src(src: &str) -> (Program, usize, String) {
        let mut dg = Diags::new("test", src);
        let toks = lex(src, &mut dg);
        let prog = parse(&toks, &mut dg);
        let text = dg.render();
        (prog, dg.count(), text)
    }

    fn ok(src: &str) -> Program {
        let (p, n, t) = parse_src(src);
        assert_eq!(n, 0, "unexpected errors:\n{}", t);
        p
    }

    #[test]
    fn empty_main_program() {
        let p = ok("fn main() -> i32 { return 0 }");
        assert_eq!(p.funcs.len(), 1);
        assert_eq!(p.funcs[0].name, "main");
        assert!(p.expr_count > 0);
    }

    #[test]
    fn expr_ids_are_continuous() {
        let p = ok("fn main() -> i32 { let a: i32 = 1 + 2 * 3\n return a }");
        // 1, 2, 3, 2*3, 1+..., a  => 6 expressions
        assert_eq!(p.expr_count, 6);
    }

    fn dump(e: &Expr) -> String {
        match &e.kind {
            // ROUND IFEXPR
            ExprKind::IfElse(c, a, b) => {
                format!("(if {} {} {})", dump(c), dump(a), dump(b))
            }
            ExprKind::Int(v) => format!("{}", v),
            ExprKind::Float(bits, _) => format!("{}", f64::from_bits(*bits)),
            ExprKind::FloatF32(bits) => format!("{}f", f32::from_bits(*bits)),
            ExprKind::Bool(b) => format!("{}", b),
            ExprKind::Ident(n) => n.clone(),
            // ROUND 70: the text literal carries its array literal inside.
            ExprKind::Text(_, inner) => dump(inner),
            ExprKind::Lambda(d) => format!("fn#{}", d.id),
            ExprKind::Unary(op, a) => format!(
                "({}{})",
                match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                    UnOp::BitNot => "~",
                    UnOp::AddrOf => "&",
                    UnOp::InoutOf => "inout ",
                    UnOp::Deref => "*",
                },
                dump(a)
            ),
            ExprKind::Binary(op, a, b) => format!("({} {} {})", dump(a), op.text(), dump(b)),
            ExprKind::Field(b, n, _) => format!("({}.{})", dump(b), n),
            ExprKind::Index(b, i) => format!("({}[{}])", dump(b), dump(i)),
            ExprKind::Call(n, a, _) => {
                let args: Vec<String> = a.iter().map(dump).collect();
                format!("{}({})", n, args.join(","))
            }
            ExprKind::Named(n, v, _) => format!("{}:{}", n, dump(v)),
            ExprKind::Syscall(a) => {
                let args: Vec<String> = a.iter().map(dump).collect();
                format!("syscall({})", args.join(","))
            }
            ExprKind::Cast(b, _) => format!("({} as T)", dump(b)),
            ExprKind::StructLit(n, f, _) => {
                let fs: Vec<String> = f.iter().map(|(k, v, _)| format!("{}:{}", k, dump(v))).collect();
                format!("{}{{{}}}", n, fs.join(","))
            }
            ExprKind::ArrayLit(e) => {
                let es: Vec<String> = e.iter().map(dump).collect();
                format!("[{}]", es.join(","))
            }
            ExprKind::ArrayRepeat(v, n) => format!("[{}; {}]", dump(v), dump(n)),
        }
    }

    fn first_expr(src: &str) -> String {
        let p = ok(&format!("fn main() -> i32 {{ let t: i32 = {}\n return 0 }}", src));
        match &p.funcs[0].body.stmts[0] {
            Stmt::Let { init, .. } => dump(init),
            other => panic!("expected let, {:?}", other),
        }
    }

    #[test]
    fn precedence_after_ebnf() {
        assert_eq!(first_expr("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(first_expr("1 | 2 & 3"), "(1 | (2 & 3))");
        assert_eq!(first_expr("1 + 2 << 3"), "(1 + (2 << 3))");
        assert_eq!(first_expr("a && b || c && d"), "((a && b) || (c && d))");
        assert_eq!(first_expr("1 < 2 && 3 > 4"), "((1 < 2) && (3 > 4))");
        assert_eq!(first_expr("-a * !b"), "((-a) * (!b))");
        assert_eq!(first_expr("*p + 1"), "((*p) + 1)");
        assert_eq!(first_expr("&a"), "(&a)");
        assert_eq!(first_expr("a.b[1].c"), "(((a.b)[1]).c)");
        assert_eq!(first_expr("f(1, 2) + g()"), "(f(1,2) + g())");
        assert_eq!(first_expr("1 - 2 - 3"), "((1 - 2) - 3)");
        assert_eq!(first_expr("x as i32 + 1"), "((x as T) + 1)");
        assert_eq!(first_expr("(1 + 2) * 3"), "((1 + 2) * 3)");
    }

    #[test]
    fn semicolon_is_optional() {
        let p = ok("fn main() -> i32 {\n let a: i32 = 1;;\n var b: i32 = 2\n b = a + b\n return b\n}");
        assert_eq!(p.funcs[0].body.stmts.len(), 4);
    }

    #[test]
    fn line_end_finished_the_stmt() {
        // `*p = ...` on the next line is NO multiplication.
        let p = ok("fn main() -> i32 {\n var a: i32 = 1\n var p: *mut i32 = &a\n *p = 2\n return a\n}");
        match &p.funcs[0].body.stmts[2] {
            Stmt::Assign { target, .. } => match &target.kind {
                ExprKind::Unary(UnOp::Deref, _) => {}
                other => panic!("{:?}", other),
            },
            other => panic!("expected assignment, {:?}", other),
        }
        // An operator at the END OF A LINE continues the expression, though,
        // and inside brackets a line break does so too.
        let p2 = ok("fn f(a: i32, b: i32) -> i32 { return a }\nfn main() -> i32 {\n let s: i32 = 1 +\n 2\n let t: i32 = f(1,\n 2)\n return s + t\n}");
        assert_eq!(p2.funcs[1].body.stmts.len(), 3);
        // `a` and `(b)` on two lines are two statements, no call.
        let p3 = ok("fn main() -> i32 {\n let a: i32 = 1\n a\n (a)\n return a\n}");
        assert_eq!(p3.funcs[0].body.stmts.len(), 4);
    }

    #[test]
    fn struct_and_const_and_profile() {
        let p = ok("profile app\nstruct P { x: i32, y: i32 }\nconst M: i32 = 7\nfn main() -> i32 { let p: P = P{ x: 1, y: 2 }\n return p.x }");
        assert_eq!(p.structs.len(), 1);
        assert_eq!(p.structs[0].fields.len(), 2);
        assert_eq!(p.consts.len(), 1);
        assert_eq!(p.profile.as_ref().map(|x| x.0.clone()), Some("app".to_string()));
    }

    #[test]
    fn cond_without_struct_literal() {
        let p = ok("fn main() -> i32 { var x: i32 = 0\n while x < 3 { x = x + 1 }\n if x == 3 { return 0 } else { return 1 } }");
        assert_eq!(p.funcs[0].body.stmts.len(), 3);
    }

    #[test]
    fn types_and_arrays() {
        let p = ok("fn f(p: *mut u8, a: [i32; 4]) -> *u8 { return p as *u8 }\nfn main() -> i32 { return 0 }");
        assert_eq!(p.funcs.len(), 2);
        assert_eq!(p.funcs[0].params.len(), 2);
    }

    #[test]
    fn else_if_chain() {
        let p = ok("fn main() -> i32 { if false { return 1 } else if true { return 2 } else { return 3 } }");
        match &p.funcs[0].body.stmts[0] {
            Stmt::If { els: Some(b), .. } => match b.as_ref() {
                Stmt::If { .. } => {}
                other => panic!("expected else-if, {:?}", other),
            },
            other => panic!("expected if, {:?}", other),
        }
    }

    #[test]
    fn several_error_become_reported() {
        let src = "fn main() -> i32 {\n    let x = add(1, 2 ;\n    let = 3\n    return 0\n}\n";
        let (_, n, text) = parse_src(src);
        assert!(n >= 2, "expected several errors, got {}:\n{}", n, text);
        assert!(text.contains("2:22"), "position missing:\n{}", text);
        assert!(text.contains("expected ')'"), "message missing:\n{}", text);
    }

    #[test]
    fn error_in_two_funcs() {
        let src = "fn a() -> i32 { return ) }\nfn b() -> i32 { return * }\n";
        let (_, n, text) = parse_src(src);
        assert!(n >= 2, "{}", text);
    }

    #[test]
    fn no_hanger_at_abort() {
        for src in [
            "fn",
            "fn main(",
            "fn main() -> {",
            "fn main() -> i32 { let",
            "fn main() -> i32 { return 1 +",
            "struct",
            "struct P { x:",
            "const",
            "profile",
            "}",
            "fn main() -> i32 { if { } }",
            "fn main() -> i32 { a[ }",
            "fn main() -> i32 { P{ x: } }",
            "fn main() -> i32 { syscall( }",
        ] {
            let (_, n, _) = parse_src(src);
            assert!(n >= 1, "expected error for {:?}", src);
        }
    }

    #[test]
    fn depth_nesting_breaks_clean_ab() {
        let deep = format!("fn main() -> i32 {{ return {}1{} }}", "(".repeat(500), ")".repeat(500));
        let (_, n, _) = parse_src(&deep);
        assert!(n >= 1);
        let deep2 = format!("fn main() -> i32 {{ return {}1 }}", "-".repeat(500));
        let (_, n2, _) = parse_src(&deep2);
        assert!(n2 >= 1);
        let deep3 = format!(
            "fn main() -> i32 {{ {} return 0 {} }}",
            "{".repeat(400),
            "}".repeat(400)
        );
        let (_, n3, _) = parse_src(&deep3);
        assert!(n3 >= 1);
    }

    #[test]
    fn compare_is_not_associative() {
        let (_, n, text) = parse_src("fn main() -> i32 { let b: bool = 1 < 2 < 3\n return 0 }");
        assert!(n >= 1);
        assert!(text.contains("not chainable"), "{}", text);
    }

    #[test]
    fn extern_with_body_is_rejected() {
        // Round 75: `extern fn` no longer means "unsupported" — but it still
        // MUST NOT have a body (that would defeat the point of a declaration
        // without one).
        let (_p, n, text) = parse_src("extern fn write(fd: i32) -> i32 { return 0 }\nfn main() -> i32 { return 0 }");
        assert!(n >= 1);
        assert!(text.contains("no body"), "{}", text);
    }

    #[test]
    fn extern_fn_is_parsed_without_a_body() {
        // Round 75 (SPEC §14.5): `extern fn` IS supported now — a
        // declaration terminated with ';', no block, no FIR body.
        let p = ok("extern fn write(fd: i32, buf: *u8, n: usize) -> i64;\nfn main() -> i32 { return 0 }");
        assert_eq!(p.funcs.len(), 2);
        let ext = &p.funcs[0];
        assert_eq!(ext.name, "write");
        assert!(ext.body.stmts.is_empty());
        assert!(ext.extern_info.is_some());
        assert_eq!(ext.extern_info.as_ref().unwrap().link_name, None);
    }

    #[test]
    fn extern_fn_with_link_name() {
        let p = ok("#[link_name(exit)]\nextern fn c_exit(code: i32) -> i32;\nfn main() -> i32 { return 0 }");
        let ext = &p.funcs[0];
        assert_eq!(ext.name, "c_exit");
        assert_eq!(ext.extern_info.as_ref().unwrap().link_name.as_deref(), Some("exit"));
    }

    #[test]
    fn syscall_becomes_recognized() {
        let p = ok("fn main() -> i32 { let r: i64 = syscall(1 as i64, 1 as i64, 0 as i64, 0 as i64)\n return 0 }");
        match &p.funcs[0].body.stmts[0] {
            Stmt::Let { init, .. } => match &init.kind {
                ExprKind::Syscall(a) => assert_eq!(a.len(), 4),
                other => panic!("{:?}", other),
            },
            other => panic!("{:?}", other),
        }
    }
}

/// Type constructors that `SPEC.md` describes but stage 0 does not build.
/// They get a clear error of their own rather than a syntax error —
/// `SPEC.md` §14 lists them under "not contained".
fn not_implemented_ty(name: &str) -> Option<&'static str> {
    match name {
        "secret" => Some("secret[T] and the constant-time primitives (SPEC §9) are not implemented; see ACCEPTANCE.md"),
        "Rc" | "Arc" | "Weak" => Some("Rc/Arc/Weak (SPEC §3.4) are not implemented; see ACCEPTANCE.md"),
        _ => None,
    }
}
