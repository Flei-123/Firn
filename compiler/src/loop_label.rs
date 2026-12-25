// SPDX-License-Identifier: MPL-2.0
//! Loop labels: `outer: for ..`, `break outer`, `continue outer`. The parser
//! turns a label into the number of loops the jump crosses.
//!
//! Twin: lib/firnc1/looplabel.fi.

use crate::ast::Stmt;
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;

impl<'a> Parser<'a> {
    fn kind_ahead(&self, n: usize) -> Option<&TokKind> {
        self.toks.get(self.pos + n).map(|t| &t.kind)
    }

    pub(crate) fn at_loop_label(&self) -> bool {
        matches!(self.kind(), TokKind::Ident(_))
            && matches!(self.kind_ahead(1), Some(TokKind::Colon))
            && matches!(self.kind_ahead(2), Some(TokKind::KwFor | TokKind::KwWhile))
    }

    /// The current token is the label.
    pub(crate) fn labelled_loop(&mut self) -> Stmt {
        let name = self.kind().text().to_string();
        self.bump();
        self.bump(); // ':'
        self.labels.push((name, self.loop_depth + 1));
        let stmt = self.stmt();
        self.labels.pop();
        stmt
    }

    /// The optional label behind `break` / `continue` (on the same line).
    pub(crate) fn jump_levels(&mut self, jump: Span) -> u32 {
        if !matches!(self.kind(), TokKind::Ident(_)) || self.at_line_start() {
            return 0;
        }
        let name = self.kind().text().to_string();
        let at = self.bump();
        match self.labels.iter().rev().find(|(n, _)| *n == name) {
            Some(&(_, depth)) => {
                let levels = self.loop_depth.saturating_sub(depth);
                // The state machine of an `async fn` knows one loop target only.
                if levels > 0 && self.in_async {
                    self.dg.error(at, "a jump to an outer loop is not supported in 'async fn' yet");
                }
                levels
            }
            None => {
                let note = format!("write '{}: for ..' or '{}: while ..' in front of the loop", name, name);
                self.dg.error_note(Parser::join(jump, at), format!("unknown label '{}'", name), note);
                0
            }
        }
    }
}
