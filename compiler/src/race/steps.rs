// SPDX-License-Identifier: MPL-2.0
//! What a function does as far as the race check cares, in the order it does it.
//!
//! `trace.rs` reads the steps off the syntax tree, `walk.rs` follows them. A partial
//! check (`recheck/`) gets those of an unchanged function from the last full one.

use crate::diag::Span;
use crate::recheck::{Reader, Writer};

#[derive(Debug, PartialEq)]
pub(super) enum Step {
    /// Reads or writes a watched static. `span` is not stored.
    Touch { name: String, write: bool, span: Span },
    Call(String),
    Lock,
    Unlock,
    /// A lock taken inside ends with it.
    Block(Vec<Step>),
    /// One of the two runs.
    Either(Vec<Step>, Vec<Step>),
    Loop(Vec<Step>),
    Start { entry: Entry, at_least: u32 },
    Join,
    /// `thread.scope`: waits for the threads its body starts.
    Scope(Vec<Step>),
}

/// What a new thread runs.
#[derive(Debug, PartialEq)]
pub(super) enum Entry {
    Function(String),
    Closure(Vec<Step>),
}

impl Step {
    /// Does nothing the check has to follow? A lock alone only protects what is not there.
    fn is_idle(&self) -> bool {
        match self {
            Step::Lock | Step::Unlock => true,
            Step::Block(s) | Step::Loop(s) | Step::Scope(s) => s.iter().all(Step::is_idle),
            Step::Either(a, b) => a.iter().chain(b).all(Step::is_idle),
            Step::Touch { .. } | Step::Call(_) | Step::Start { .. } | Step::Join => false,
        }
    }

    /// The step without calls of functions that do nothing; `matters` knows the others.
    fn pruned(self, matters: &dyn Fn(&str) -> bool) -> Option<Step> {
        let step = match self {
            Step::Call(name) if !matters(&name) => return None,
            Step::Block(s) => Step::Block(pruned(s, matters)),
            Step::Loop(s) => Step::Loop(pruned(s, matters)),
            Step::Scope(s) => Step::Scope(pruned(s, matters)),
            Step::Either(a, b) => Step::Either(pruned(a, matters), pruned(b, matters)),
            Step::Start { entry: Entry::Closure(s), at_least } => {
                Step::Start { entry: Entry::Closure(pruned(s, matters)), at_least }
            }
            other => other,
        };
        let is_empty_part = matches!(step, Step::Block(_) | Step::Loop(_) | Step::Scope(_) | Step::Either(..)) && step.is_idle();
        (!is_empty_part).then_some(step)
    }

    fn each_call<'a>(&'a self, found: &mut dyn FnMut(&'a str)) {
        match self {
            Step::Call(name) | Step::Start { entry: Entry::Function(name), .. } => found(name),
            Step::Block(s) | Step::Loop(s) | Step::Scope(s) | Step::Start { entry: Entry::Closure(s), .. } => {
                each_call(s, found)
            }
            Step::Either(a, b) => {
                each_call(a, found);
                each_call(b, found);
            }
            Step::Touch { .. } | Step::Lock | Step::Unlock | Step::Join => {}
        }
    }

    /// Something to follow besides a call?
    fn acts(&self) -> bool {
        match self {
            Step::Touch { .. } | Step::Start { .. } | Step::Join => true,
            Step::Block(s) | Step::Loop(s) | Step::Scope(s) => acts(s),
            Step::Either(a, b) => acts(a) || acts(b),
            Step::Call(_) | Step::Lock | Step::Unlock => false,
        }
    }
}

pub(super) fn acts(steps: &[Step]) -> bool {
    steps.iter().any(Step::acts)
}

pub(super) fn each_call<'a>(steps: &'a [Step], found: &mut dyn FnMut(&'a str)) {
    steps.iter().for_each(|s| s.each_call(found));
}

/// Empty if nothing is left to follow.
pub(super) fn pruned(steps: Vec<Step>, matters: &dyn Fn(&str) -> bool) -> Vec<Step> {
    let left: Vec<Step> = steps.into_iter().filter_map(|s| s.pruned(matters)).collect();
    if left.iter().all(Step::is_idle) {
        return Vec::new();
    }
    left
}

// ------------------------------------------------------------------ Bytes

const TOUCH: u8 = 0;
const CALL: u8 = 1;
const LOCK: u8 = 2;
const UNLOCK: u8 = 3;
const BLOCK: u8 = 4;
const EITHER: u8 = 5;
const LOOP: u8 = 6;
const START_FUNCTION: u8 = 7;
const START_CLOSURE: u8 = 8;
const JOIN: u8 = 9;
const SCOPE: u8 = 10;

pub(super) fn as_bytes(steps: &[Step]) -> Vec<u8> {
    let mut out = Writer::default();
    if !steps.is_empty() {
        write_all(steps, &mut out);
    }
    out.bytes
}

pub(super) fn from_bytes(bytes: &[u8]) -> Vec<Step> {
    read_all(&mut Reader::new(bytes)).unwrap_or_default()
}

fn write_all(steps: &[Step], out: &mut Writer) {
    out.length(steps.len());
    steps.iter().for_each(|s| write(s, out));
}

fn write(step: &Step, out: &mut Writer) {
    let mut part = |code: u8, steps: &[Step]| {
        out.byte(code);
        write_all(steps, out);
    };
    match step {
        Step::Block(s) => part(BLOCK, s),
        Step::Loop(s) => part(LOOP, s),
        Step::Scope(s) => part(SCOPE, s),
        Step::Either(a, b) => {
            part(EITHER, a);
            write_all(b, out);
        }
        Step::Touch { name, write, .. } => {
            out.byte(TOUCH);
            out.byte(u8::from(*write));
            out.text(name);
        }
        Step::Call(name) => {
            out.byte(CALL);
            out.text(name);
        }
        Step::Start { entry, at_least } => {
            out.byte(if matches!(entry, Entry::Function(_)) { START_FUNCTION } else { START_CLOSURE });
            out.number((*at_least).into());
            match entry {
                Entry::Function(name) => out.text(name),
                Entry::Closure(steps) => write_all(steps, out),
            }
        }
        Step::Lock => out.byte(LOCK),
        Step::Unlock => out.byte(UNLOCK),
        Step::Join => out.byte(JOIN),
    }
}

fn read_all(r: &mut Reader) -> Option<Vec<Step>> {
    r.list(read)
}

fn read(r: &mut Reader) -> Option<Step> {
    Some(match r.byte()? {
        TOUCH => {
            let write = r.byte()? != 0;
            Step::Touch { name: r.text()?.to_string(), write, span: Span::none() }
        }
        CALL => Step::Call(r.text()?.to_string()),
        LOCK => Step::Lock,
        UNLOCK => Step::Unlock,
        BLOCK => Step::Block(read_all(r)?),
        EITHER => Step::Either(read_all(r)?, read_all(r)?),
        LOOP => Step::Loop(read_all(r)?),
        START_FUNCTION => {
            let at_least = r.small()?;
            Step::Start { entry: Entry::Function(r.text()?.to_string()), at_least }
        }
        START_CLOSURE => {
            let at_least = r.small()?;
            Step::Start { entry: Entry::Closure(read_all(r)?), at_least }
        }
        JOIN => Step::Join,
        SCOPE => Step::Scope(read_all(r)?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(name: &str) -> Step {
        Step::Touch { name: name.to_string(), write: true, span: Span::none() }
    }

    #[test]
    fn steps_come_back() {
        let steps = vec![
            touch("a"),
            Step::Either(vec![Step::Lock, Step::Unlock], vec![Step::Call("f".into())]),
            Step::Loop(vec![Step::Start { entry: Entry::Closure(vec![touch("b")]), at_least: 2 }]),
            Step::Scope(vec![Step::Start { entry: Entry::Function("g".into()), at_least: 1 }, Step::Join]),
        ];
        assert_eq!(from_bytes(&as_bytes(&steps)), steps);
        assert!(as_bytes(&[]).is_empty() && from_bytes(&[]).is_empty());
    }

    #[test]
    fn only_what_matters_stays() {
        let call = |name: &str| Step::Call(name.to_string());
        let idle = vec![Step::Lock, Step::Block(vec![call("quiet")]), Step::Unlock];
        assert!(pruned(idle, &|name| name != "quiet").is_empty());
        let steps = vec![Step::Lock, call("quiet"), Step::Block(vec![call("busy")])];
        assert_eq!(pruned(steps, &|name| name != "quiet"), vec![Step::Lock, Step::Block(vec![call("busy")])]);
    }
}
