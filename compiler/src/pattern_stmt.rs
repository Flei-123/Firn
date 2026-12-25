// SPDX-License-Identifier: MPL-2.0
//! Patterns outside `match`: `if let`, `while let`, `let .. else`, `let` and
//! `for` heads. Each of them is a `match` behind the parser, so there is one
//! pattern check and one lowering.
//!
//! Twin: lib/firnc1/patstmt.fi.

use crate::ast::{Block, Expr, ExprKind, Stmt};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::match_pattern::{Pattern, NONE};
use crate::parser::Parser;
use crate::sema_match::{Arm, MatchInfo, MatchKind, MatchOrigin};

/// A `let` or `for` head whose pattern still waits for the statements it covers.
pub(crate) struct PendingPattern {
    pat: Pattern,
    tmp: String,
    els: Option<Block>,
    span: Span,
}

impl PendingPattern {
    pub(crate) fn span(&self) -> Span {
        self.span
    }
}

/// `PATTERN = expression` behind `if let` / `while let`.
struct LetHead {
    pat: Pattern,
    tmp: String,
    scrutinee: Expr,
}

impl<'a> Parser<'a> {
    fn token_at(&self, i: usize) -> Option<&TokKind> {
        self.toks.get(i).map(|t| &t.kind)
    }

    /// Does the token after position `i` turn a name into a constructor,
    /// struct or `@` pattern?
    fn name_continues(&self, i: usize) -> bool {
        match self.token_at(i + 1) {
            Some(TokKind::LParen | TokKind::LBrace | TokKind::Dot | TokKind::At | TokKind::LBracket) => true,
            Some(TokKind::Colon) => matches!(self.token_at(i + 2), Some(TokKind::Colon)),
            _ => false,
        }
    }

    /// Is this `(..)` more than names, `_` and nested tuples?
    fn tuple_needs_match(&self) -> bool {
        let mut depth = 0usize;
        let mut i = self.pos;
        while let Some(tok) = self.token_at(i) {
            match tok {
                TokKind::LParen => depth += 1,
                TokKind::RParen if depth <= 1 => return false,
                TokKind::RParen => depth -= 1,
                TokKind::Comma => {}
                TokKind::Ident(n) if n != NONE && !self.name_continues(i) => {}
                TokKind::Eof => return false,
                _ => return true,
            }
            i += 1;
        }
        false
    }

    /// Behind `let` / `var` / `for`: does a pattern start here which the plain
    /// name and tuple forms cannot express?
    pub(crate) fn at_pattern_head(&self) -> bool {
        match self.kind() {
            TokKind::LBracket | TokKind::Int(_) | TokKind::Str(..) => true,
            TokKind::KwTrue | TokKind::KwFalse | TokKind::Minus => true,
            TokKind::LParen => self.tuple_needs_match(),
            TokKind::Ident(n) => n == NONE || self.name_continues(self.pos),
            _ => false,
        }
    }

    fn give_up(&mut self) {
        self.recovering = false;
        self.sync_stmt();
    }

    /// The current token is `let`.
    fn let_head(&mut self, start: Span) -> Option<LetHead> {
        self.bump();
        let pat = self.pattern_alternatives();
        let Some(pat) = pat.filter(|_| self.expect(TokKind::Assign, "after the pattern of a 'let' condition")) else {
            self.give_up();
            return None;
        };
        let scrutinee = self.cond_expr();
        if self.recovering {
            self.recovering = false;
            if !self.at(&TokKind::LBrace) {
                self.sync_stmt();
                return None;
            }
        }
        let tmp = format!("__p#{}_{}", start.line, start.col);
        Some(LetHead { pat, tmp, scrutinee })
    }

    /// `match tmp { pat => yes, _ => no }`, behind `let tmp = scrutinee`.
    fn two_way(&mut self, head: LetHead, yes: Block, no: Block, span: Span) -> [Stmt; 2] {
        let hidden = Stmt::Let { name: head.tmp.clone(), mutable: false, ty: None, init: head.scrutinee, span };
        let arms = vec![arm(head.pat, yes), arm(Pattern::Wild(span), no)];
        let test = self.pattern_match(head.tmp, arms, MatchOrigin::IfLet, span);
        [hidden, test]
    }

    fn pattern_match(&mut self, tmp: String, arms: Vec<Arm>, origin: MatchOrigin, span: Span) -> Stmt {
        let subject = self.mk(span, ExprKind::Ident(tmp));
        let info = MatchInfo { subject, arms, span, kind: MatchKind::Stmt, origin };
        Stmt::Expr(self.types_match_call(info))
    }

    /// The block behind `else` of an `if let`; `else if ..` is a block of its own.
    fn if_let_else(&mut self, start: Span) -> Block {
        if !self.at(&TokKind::KwElse) {
            return Block { stmts: Vec::new(), span: start, end: start };
        }
        self.bump();
        if !self.at(&TokKind::KwIf) {
            return self.block("after 'else'");
        }
        match self.stmt_no_pre("an 'else if' condition") {
            Stmt::Block(b) => b,
            other => {
                let span = other.span();
                Block { stmts: vec![other], span, end: span }
            }
        }
    }

    /// `if let PATTERN = e { .. } else { .. }`, the parser standing on `let`.
    pub(crate) fn if_let_stmt(&mut self, start: Span) -> Stmt {
        let Some(head) = self.let_head(start) else { return Stmt::Error(start) };
        let then = self.block("after the condition of 'if let'");
        let other = self.if_let_else(start);
        let end = then.end;
        let stmts = self.two_way(head, then, other, start).into();
        Stmt::Block(Block { stmts, span: start, end })
    }

    /// `while let PATTERN = e { .. }` leaves the loop when the pattern fails.
    pub(crate) fn while_let_stmt(&mut self, start: Span) -> Stmt {
        self.no_q += 1;
        let head = self.let_head(start);
        self.no_q -= 1;
        let Some(head) = head else { return Stmt::Error(start) };
        self.loop_depth += 1;
        let body = self.block("after the condition of 'while let'");
        self.loop_depth -= 1;
        let (span, end) = (body.span, body.end);
        let leave = Block { stmts: vec![Stmt::Break(start, 0)], span: start, end: start };
        let stmts = self.two_way(head, body, leave, start).into();
        let cond = self.mk(start, ExprKind::Bool(true));
        Stmt::While { cond, body: Block { stmts, span, end }, span: start }
    }

    /// `let PATTERN = e` with an optional `else` block. Yields the hidden
    /// `let`; the block parser nests what follows into the `match`.
    pub(crate) fn let_pattern_stmt(&mut self, start: Span, mutable: bool) -> Stmt {
        let pat = self.pattern_alternatives();
        let Some(pat) = pat.filter(|_| self.expect(TokKind::Assign, "after the pattern in a 'let' statement")) else {
            self.give_up();
            return Stmt::Error(start);
        };
        let init = self.expr();
        let span = Parser::join(start, init.span);
        let els = if self.at(&TokKind::KwElse) && !self.recovering {
            self.bump();
            Some(self.block("after 'else' of 'let .. else'"))
        } else {
            None
        };
        self.end_stmt();
        if mutable {
            self.dg.error_note(span, "'var' takes a name or a tuple of names", "use 'let' with a pattern");
        }
        let tmp = format!("__p#{}_{}", start.line, start.col);
        self.pending_pattern = Some(PendingPattern { pat, tmp: tmp.clone(), els, span });
        Stmt::Let { name: tmp, mutable: false, ty: None, init, span }
    }

    /// The `match` that covers `rest` with the pattern of a `let` or `for` head.
    pub(crate) fn nest_pattern(&mut self, head: PendingPattern, rest: Block) -> Stmt {
        let span = head.span;
        let origin = if head.els.is_some() { MatchOrigin::LetElse } else { MatchOrigin::Let };
        let mut arms = vec![arm(head.pat, rest)];
        if let Some(els) = head.els {
            arms.push(arm(Pattern::Wild(span), els));
        }
        self.pattern_match(head.tmp, arms, origin, span)
    }

    /// A pattern `let` outside a block has nothing to cover.
    pub(crate) fn refuse_pending_pattern(&mut self) {
        if let Some(head) = self.pending_pattern.take() {
            self.dg.error(head.span, "a 'let' with a pattern needs a block around it");
        }
    }

    /// `PATTERN` of `for PATTERN in ..`: the loop runs over a hidden name and
    /// the body is covered by the pattern.
    pub(crate) fn for_pattern(&mut self, start: Span) -> Option<(String, PendingPattern)> {
        let at = self.span();
        let Some(pat) = self.pattern_alternatives() else {
            self.give_up();
            return None;
        };
        let tmp = format!("__p#{}_{}", start.line, start.col);
        let span = Parser::join(at, pat.span());
        Some((tmp.clone(), PendingPattern { pat, tmp, els: None, span }))
    }
}

fn arm(pat: Pattern, body: Block) -> Arm {
    let span = body.span;
    Arm { pat, body, guard_len: 0, span }
}
