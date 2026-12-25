// SPDX-License-Identifier: MPL-2.0
//! Parser of `match` and of patterns (SPEC 6.3).
//!
//! Twin: the pattern functions of lib/firnc1/parser.fi.

use crate::ast::{Block, Expr, Stmt};
use crate::lexer::TokKind;
use crate::match_pattern::{Pattern, SOME};
use crate::match_seq::Rest;
use crate::parser::Parser;
use crate::sema_match::{Arm, MatchInfo, MatchKind, MatchOrigin};

const MAX_PATTERN_DEPTH: u32 = 32;

/// The condition of `pattern if condition =>`, as the statements that lead the arm.
type Guard = Vec<Stmt>;

impl<'a> Parser<'a> {
    /// `match subject { pattern => { .. } .. }`, the parser standing on `match`.
    pub(crate) fn types_match(&mut self, kind: MatchKind) -> Option<Expr> {
        let start = self.bump();
        let saved = self.no_struct_lit;
        self.no_struct_lit = true;
        let subject = self.expr();
        self.no_struct_lit = saved;
        if !self.expect(TokKind::LBrace, "after the expression of 'match'") {
            self.recovering = false;
            if kind == MatchKind::Stmt {
                self.sync_item();
            }
            return None;
        }
        let mut arms: Vec<Arm> = Vec::new();
        loop {
            while self.eat(&TokKind::Comma) || self.eat(&TokKind::Semi) {}
            if self.at(&TokKind::RBrace) || self.at_eof() {
                break;
            }
            let before = self.pos;
            match self.match_arm(kind) {
                Some(arm) => arms.push(arm),
                None => break,
            }
            if self.pos == before {
                self.bump();
            }
        }
        let end = self.span();
        self.close(TokKind::RBrace, "at the end of 'match'");
        self.recovering = false;
        let span = Parser::join(start, end);
        if arms.is_empty() {
            self.dg.error(span, "'match' needs at least one arm");
            return None;
        }
        Some(self.types_match_call(MatchInfo { subject, arms, span, kind, origin: MatchOrigin::Match }))
    }

    fn match_arm(&mut self, kind: MatchKind) -> Option<Arm> {
        let pat = self.pattern_alternatives()?;
        let guard = if self.at(&TokKind::KwIf) { self.match_guard() } else { Guard::new() };
        if !self.types_at_fat_arrow() {
            self.error_here(format!("expected '=>' after the pattern, found '{}'", self.kind().text()));
            self.recovering = false;
            return None;
        }
        self.bump();
        self.bump();
        let body = crate::matchexpr::arm_block(self, kind != MatchKind::Stmt);
        self.recovering = false;
        let span = Parser::join(pat.span(), body.span);
        let guard_len = guard.len();
        let mut stmts = guard;
        stmts.extend(body.stmts);
        Some(Arm { pat, body: Block { stmts, span: body.span, end: body.end }, guard_len, span })
    }

    fn match_guard(&mut self) -> Guard {
        let at = self.bump();
        let outer_hoist = std::mem::take(&mut self.hoist);
        let outer_pre = std::mem::take(&mut self.pre);
        let pending_q = self.qpend.len();
        let saved = self.no_struct_lit;
        self.no_struct_lit = false;
        let cond = self.expr();
        self.no_struct_lit = saved;
        if self.qpend.len() > pending_q {
            self.qpend.truncate(pending_q);
            self.dg.error(at, "'?' is not allowed in a match guard");
        }
        let mut stmts = std::mem::replace(&mut self.hoist, outer_hoist);
        stmts.append(&mut std::mem::replace(&mut self.pre, outer_pre));
        stmts.push(Stmt::Expr(cond));
        stmts
    }

    /// `A | B | C`, or a single pattern.
    pub(crate) fn pattern_alternatives(&mut self) -> Option<Pattern> {
        let first = self.types_pattern(0)?;
        if !self.at(&TokKind::Pipe) {
            return Some(first);
        }
        let mut alts = vec![first];
        while self.eat(&TokKind::Pipe) {
            alts.push(self.types_pattern(0)?);
        }
        let span = Parser::join(alts[0].span(), alts[alts.len() - 1].span());
        Some(Pattern::Or(alts, span))
    }

    pub(crate) fn types_pattern(&mut self, depth: u32) -> Option<Pattern> {
        if depth > MAX_PATTERN_DEPTH {
            self.error_here("pattern is nested too deeply (more than 32 levels)");
            self.recovering = false;
            return None;
        }
        let sp = self.span();
        match self.kind().clone() {
            TokKind::LParen => self.tuple_match_pattern(depth),
            TokKind::LBracket => self.seq_pattern(depth),
            TokKind::KwTrue | TokKind::KwFalse => {
                let value = self.at(&TokKind::KwTrue);
                self.bump();
                Some(Pattern::Bool(value, sp))
            }
            TokKind::Int(_) | TokKind::Minus => self.number_pattern(),
            TokKind::Str(crate::strings::LitKind::Str, crate::strings::LitValue::Octets(text)) => {
                self.bump();
                Some(Pattern::Text(text, sp))
            }
            TokKind::Ident(name) => self.name_pattern(name, depth),
            other => {
                self.error_here(format!("expected a pattern, found '{}'", other.text()));
                self.recovering = false;
                None
            }
        }
    }

    fn name_pattern(&mut self, name: String, depth: u32) -> Option<Pattern> {
        let sp = self.bump();
        if name == "_" {
            return Some(Pattern::Wild(sp));
        }
        if self.eat(&TokKind::At) {
            let sub = self.types_pattern(depth + 1)?;
            let span = Parser::join(sp, sub.span());
            return Some(Pattern::At { name, sub: Box::new(sub), span });
        }
        if self.at(&TokKind::Dot) {
            return self.qualified_pattern(name, sp, depth);
        }
        if self.types_at_colon2(0) {
            self.types_eat_colon2();
            let (vname, vspan) = self.ident("after '::' in the pattern")?;
            let (subs, end) = if self.at(&TokKind::LParen) { self.sub_patterns(depth)? } else { (Vec::new(), vspan) };
            return Some(Pattern::Variant { ename: Some(name), vname, subs, span: Parser::join(sp, end) });
        }
        if self.at(&TokKind::LBrace) {
            return self.struct_pattern(name, sp, depth);
        }
        if (name == SOME || crate::errors::pattern::is_result_ctor(&name)) && self.at(&TokKind::LParen) {
            let (subs, end) = self.sub_patterns(depth)?;
            return Some(Pattern::Variant { ename: None, vname: name, subs, span: Parser::join(sp, end) });
        }
        Some(Pattern::Bind(name, sp))
    }

    /// `module.NAME` (a constant) or `module.Name { .. }`.
    fn qualified_pattern(&mut self, module: String, sp: crate::diag::Span, depth: u32) -> Option<Pattern> {
        self.bump();
        let (name, end) = self.ident("after '.' in the pattern")?;
        let full = format!("{}.{}", module, name);
        if self.at(&TokKind::LBrace) {
            return self.struct_pattern(full, sp, depth);
        }
        Some(Pattern::Const(full, Parser::join(sp, end)))
    }

    /// `( p, q, .. )` with the position of the `)`.
    fn sub_patterns(&mut self, depth: u32) -> Option<(Vec<Pattern>, crate::diag::Span)> {
        self.bump();
        let mut subs = Vec::new();
        while !self.at(&TokKind::RParen) && !self.at_eof() {
            subs.push(self.types_pattern(depth + 1)?);
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        let end = self.span();
        self.close(TokKind::RParen, "after the subpatterns");
        Some((subs, end))
    }

    /// `[..]`, the parser standing on `[`.
    fn seq_pattern(&mut self, depth: u32) -> Option<Pattern> {
        let start = self.bump();
        let mut items = Vec::new();
        let mut rest: Option<Rest> = None;
        while !self.at(&TokKind::RBracket) {
            if self.at(&TokKind::DotDot) {
                self.seq_rest(items.len(), &mut rest);
            } else {
                items.push(self.types_pattern(depth + 1)?);
            }
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        let end = self.span();
        if !self.expect(TokKind::RBracket, "after the sequence pattern") {
            return None;
        }
        Some(Pattern::Seq { items, rest, shape: None, span: Parser::join(start, end) })
    }

    /// `..` or `..name` inside a sequence pattern.
    fn seq_rest(&mut self, at: usize, rest: &mut Option<Rest>) {
        let sp = self.bump();
        let name = match self.kind().clone() {
            TokKind::Ident(n) if n != "_" => Some((n, self.bump())),
            TokKind::Ident(_) => {
                self.bump();
                None
            }
            _ => None,
        };
        if rest.is_some() {
            self.dg.error(sp, "only one '..' in a sequence pattern");
        }
        *rest = Some(Rest { at, name });
    }

    fn tuple_match_pattern(&mut self, depth: u32) -> Option<Pattern> {
        let start = self.span();
        let (subs, end) = self.sub_patterns(depth)?;
        let span = Parser::join(start, end);
        if subs.len() < 2 {
            self.dg.error(span, "a tuple pattern needs at least two elements");
            return None;
        }
        Some(Pattern::Tuple(subs, span))
    }

    /// `Name { a, b: p, .. }`, the parser standing on `{`.
    fn struct_pattern(&mut self, name: String, start: crate::diag::Span, depth: u32) -> Option<Pattern> {
        self.bump();
        let mut fields = Vec::new();
        let mut rest = false;
        while !self.at(&TokKind::RBrace) && !self.at_eof() {
            if self.eat(&TokKind::DotDot) {
                rest = true;
                break;
            }
            let (field, fsp) = self.ident("for a field of the struct pattern")?;
            let sub = if self.eat(&TokKind::Colon) {
                self.types_pattern(depth + 1)?
            } else {
                Pattern::Bind(field.clone(), fsp)
            };
            fields.push((field, sub));
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        let end = self.span();
        if !self.expect(TokKind::RBrace, "at the end of the struct pattern ('..' stands last)") {
            return None;
        }
        Some(Pattern::Struct { name, fields, rest, span: Parser::join(start, end) })
    }

    fn number_pattern(&mut self) -> Option<Pattern> {
        let sp = self.span();
        let lo = self.pattern_int()?;
        if !self.eat(&TokKind::DotDot) {
            return Some(Pattern::Int(lo, sp));
        }
        let inclusive = self.eat(&TokKind::Assign);
        let hisp = self.span();
        let hi = self.pattern_int()?;
        let span = Parser::join(sp, hisp);
        if (inclusive && hi < lo) || (!inclusive && hi <= lo) {
            self.dg.error(span, "the range in the pattern is empty (upper bound too small)");
            return None;
        }
        Some(Pattern::Range { lo, hi, inclusive, span })
    }

    fn pattern_int(&mut self) -> Option<i128> {
        let neg = self.eat(&TokKind::Minus);
        match self.kind().clone() {
            TokKind::Int(v) => {
                self.bump();
                Some(if neg { -v } else { v })
            }
            other => {
                self.error_here(format!("expected an integer in the pattern, found '{}'", other.text()));
                self.recovering = false;
                None
            }
        }
    }
}
