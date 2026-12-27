// SPDX-License-Identifier: MPL-2.0
//! Follows the program in execution order, from `main` and then from every thread
//! start, and records each unlocked access to a watched static.
//!
//! "Locked" is lexical: between `thread_lock` and `thread_unlock`, and in the rest of a
//! block that binds a guard of a `Mutex` or `RwLock`.

use super::steps::{Entry, Step};
use super::traces::Traces;
use crate::diag::Span;
use crate::fx::HashMap;

pub(super) const MAIN: usize = 0;

pub(super) struct Access {
    pub(super) name: String,
    pub(super) thread: usize,
    pub(super) write: bool,
    /// in `main`: while threads may be running
    pub(super) concurrent: bool,
    pub(super) span: Span,
}

#[derive(Default)]
pub(super) struct Found {
    pub(super) accesses: Vec<Access>,
    /// instances of thread `i + 1`
    threads: Vec<u32>,
}

impl Found {
    pub(super) fn instances(&self, thread: usize) -> u32 {
        thread.checked_sub(1).and_then(|i| self.threads.get(i)).copied().unwrap_or(1)
    }
}

struct Walker<'a> {
    traces: &'a Traces,
    found: Found,
    pending: Vec<&'a Entry>,
    /// (function, thread, threads running, locked) -> threads running afterwards
    seen: HashMap<(&'a str, usize, bool, bool), u32>,
    thread: usize,
    running: u32,
    locked: u32,
    loops: u32,
}

pub(super) fn walk(traces: &Traces) -> Found {
    let mut w = Walker {
        traces,
        found: Found::default(),
        pending: Vec::new(),
        seen: HashMap::default(),
        thread: MAIN,
        running: 0,
        locked: 0,
        loops: 0,
    };
    w.function("main");
    let mut next = 0;
    while let Some(entry) = w.pending.get(next).copied() {
        next += 1;
        (w.thread, w.running, w.locked, w.loops) = (next, 1, 0, 0);
        match entry {
            Entry::Function(name) => w.function(name),
            Entry::Closure(steps) => w.steps(steps),
        }
    }
    w.found
}

impl<'a> Walker<'a> {
    /// The locks and loops of the caller reach into the callee.
    fn function(&mut self, name: &str) {
        let Some((name, steps)) = self.traces.get_key_value(name) else { return };
        let key = (name.as_str(), self.thread, self.running > 0, self.locked > 0);
        if let Some(after) = self.seen.get(&key) {
            self.running = self.running.max(*after);
            return;
        }
        self.seen.insert(key, self.running);
        self.steps(steps);
        self.seen.insert(key, self.running);
    }

    fn steps(&mut self, steps: &'a [Step]) {
        steps.iter().for_each(|s| self.step(s));
    }

    fn step(&mut self, step: &'a Step) {
        match step {
            Step::Touch { name, write, span } => self.touch(name, *write, *span),
            Step::Call(name) => self.function(name),
            Step::Lock => self.locked += 1,
            Step::Unlock => self.locked = self.locked.saturating_sub(1),
            Step::Block(steps) => {
                let locked = self.locked;
                self.steps(steps);
                self.locked = locked;
            }
            Step::Either(then, els) => {
                let before = self.running;
                self.steps(then);
                let after = std::mem::replace(&mut self.running, before);
                self.steps(els);
                self.running = self.running.max(after);
            }
            Step::Loop(steps) => {
                self.loops += 1;
                self.steps(steps);
                self.loops -= 1;
            }
            Step::Start { entry, at_least } => self.start(entry, *at_least),
            // a join in a loop collects every handle
            Step::Join => self.running = if self.loops > 0 { 0 } else { self.running.saturating_sub(1) },
            Step::Scope(steps) => {
                let running = self.running;
                self.steps(steps);
                self.running = running;
            }
        }
    }

    fn touch(&mut self, name: &str, write: bool, span: Span) {
        if self.locked == 0 {
            let concurrent = self.thread != MAIN || self.running > 0;
            self.found.accesses.push(Access { name: name.to_string(), thread: self.thread, write, concurrent, span });
        }
    }

    fn start(&mut self, entry: &'a Entry, at_least: u32) {
        // Started in a loop or by a thread: more than one instance may run.
        let many = self.loops > 0 || self.thread != MAIN;
        let instances = if many { at_least.max(2) } else { at_least };
        // The same call site is walked once per caller state; it is one thread.
        let is_known = many && self.pending.iter().any(|e| is_same(e, entry));
        if !is_known {
            self.pending.push(entry);
            self.found.threads.push(instances);
        }
        self.running = self.running.saturating_add(instances);
    }
}

fn is_same(a: &Entry, b: &Entry) -> bool {
    match (a, b) {
        (Entry::Function(x), Entry::Function(y)) => x == y,
        _ => std::ptr::eq(a, b),
    }
}
