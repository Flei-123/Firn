// SPDX-License-Identifier: MPL-2.0
//! `match` at compile time (r1725): integers, bools, ranges, alternatives and
//! bindings. The arms sit in the `match` registry, not in the syntax tree.

use super::{Env, Error, Execution, Flow, Shape, Slot, Value};
use crate::ast::{Block, Stmt};
use crate::fx::HashMap;
use crate::sema_match::{match_index_of, match_info, MatchInfo, MatchKind, Pattern};

/// The `match` a call named `name` stands for.
pub(super) fn match_of(name: &str) -> Option<MatchInfo> {
    match_index_of(name).and_then(match_info)
}

impl<'a> Execution<'a> {
    /// Runs the first arm that fits. A value `match` also yields the value of
    /// the arm's last expression.
    pub(super) fn run_match(&mut self, info: &MatchInfo, env: &mut Env, depth: u32) -> Result<(Flow, Value), Error> {
        let subject = self.expr(&info.subject, env, depth)?;
        for arm in &info.arms {
            if !self.fits(&arm.pat, subject)? {
                continue;
            }
            let mut scope: HashMap<String, Slot> = HashMap::default();
            if let Pattern::Bind(name, _) = &arm.pat {
                scope.insert(name.clone(), Slot { value: Value::Int(subject), shape: Shape::Any });
            }
            env.push(scope);
            let result = self.arm(info.kind, &arm.body, env, depth);
            env.pop();
            return result;
        }
        Err((info.span, "comptime: no arm of this 'match' fits the value".to_string()))
    }

    /// Like `run_match` where a value is needed.
    pub(super) fn match_value(&mut self, info: &MatchInfo, env: &mut Env, depth: u32) -> Result<Value, Error> {
        match self.run_match(info, env, depth)? {
            (Flow::Next, value) => Ok(value),
            _ => Err((info.span, "comptime: a 'match' value cannot leave with 'return', 'break' or 'continue'".to_string())),
        }
    }

    fn fits(&mut self, pat: &Pattern, v: i128) -> Result<bool, Error> {
        Ok(match pat {
            Pattern::Wild(_) => true,
            // a name that is a `const` means its value
            Pattern::Bind(name, _) | Pattern::Const(name, _) => match self.consts.get(name) {
                Some((_, k)) => *k == v,
                None => true,
            },
            Pattern::Int(x, _) => *x == v,
            Pattern::Bool(b, _) => i128::from(*b) == v,
            Pattern::Range { lo, hi, inclusive, .. } => v >= *lo && (v < *hi || (*inclusive && v == *hi)),
            Pattern::Or(alts, _) => {
                for alt in alts {
                    if self.fits(alt, v)? {
                        return Ok(true);
                    }
                }
                false
            }
            Pattern::Variant { span, .. } => {
                return Err((*span, "comptime: 'match' over an enum is not possible at compile time".to_string()))
            }
            Pattern::Tuple(_, span) => {
                return Err((*span, "comptime: 'match' over a tuple is not possible at compile time".to_string()))
            }
        })
    }

    fn arm(&mut self, kind: MatchKind, body: &Block, env: &mut Env, depth: u32) -> Result<(Flow, Value), Error> {
        if kind == MatchKind::Stmt {
            return Ok((self.block(body, env, depth)?, Value::Int(0)));
        }
        let Some((Stmt::Expr(tail), head)) = body.stmts.split_last() else {
            return Err((body.span, "comptime: this 'match' arm has no value".to_string()));
        };
        for s in head {
            match self.stmt(s, env, depth)? {
                Flow::Next => {}
                flow => return Ok((flow, Value::Int(0))),
            }
        }
        Ok((Flow::Next, self.value(tail, env, depth)?))
    }
}
