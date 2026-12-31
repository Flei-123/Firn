//! What a function does to views, seen from its caller: which arguments the
//! result looks into and which it keeps inside another argument. Computed from
//! the body, once per function, while the function itself is checked.

use super::flow::Flow;
use super::state::{Cause, Entry, Origin, State, Target};
use crate::ast::{ExprId, FnDecl, LambdaDecl};
use crate::diag::Span;
use crate::fx::HashMap;
use crate::recheck::{self, Reader, Topic, Writer};
use std::rc::Rc;

#[derive(Default)]
pub(super) struct Summary {
    /// Owners `#<n>..` or `static`s the result looks into.
    pub result: Vec<Origin>,
    /// `(#<n>.., owner)`: what ends up stored behind a pointer parameter.
    pub stores: Vec<(String, Origin)>,
}

impl Summary {
    fn as_bytes(&self) -> Vec<u8> {
        let mut out = Writer::default();
        if self.result.is_empty() && self.stores.is_empty() {
            return out.bytes;
        }
        out.length(self.result.len());
        self.result.iter().for_each(|o| o.write(&mut out));
        out.length(self.stores.len());
        for (place, origin) in &self.stores {
            out.text(place);
            origin.write(&mut out);
        }
        out.bytes
    }

    /// `bits_put(p, v)` copies octets, so its body shows no store of `v` in `*p`.
    fn raw_put(at: Span) -> Summary {
        let value = Origin::new("#1".to_string(), Target::Value, at);
        Summary { result: Vec::new(), stores: vec![("#0".to_string(), value)] }
    }

    /// What the last full check found out about a function that is left out here.
    fn stored(f: &FnDecl) -> Summary {
        let fact = recheck::fact(Topic::Views, &f.name);
        let mut r = Reader::new(&fact);
        Summary {
            result: r.list(Origin::read).unwrap_or_default(),
            stores: r.list(|r| Some((r.text()?.to_string(), Origin::read(r)?))).unwrap_or_default(),
        }
    }
}

/// The state of the walk that belongs to one function.
#[derive(Default)]
pub(super) struct Frame {
    pub params: Vec<String>,
    /// Which parameters are pointers: what is stored behind them stays.
    pub pointer: Vec<bool>,
    /// Container storage reached through pointers made of numbers (raw_storage.rs).
    pub raw: Vec<String>,
    /// What holds where `break` and where `continue` leave the loop body.
    pub breaks: State,
    pub continues: State,
    /// Labelled jumps still crossing loops: (loops left, is `continue`, state).
    pub far_jumps: Vec<(u32, bool, State)>,
    /// Inside `defer`: the statement runs at the end of the block, so what it
    /// frees is still alive for everything that follows here.
    pub deferred: bool,
    /// What the `defer`s of the open blocks will free.
    pub pending: Vec<(String, Cause, Span)>,
    /// Locals, with whether leaving their scope runs a `drop`.
    pub locals: HashMap<String, bool>,
    /// Locals that hold a closure borrowing its captures.
    pub closures: HashMap<String, Rc<LambdaDecl>>,
    /// Inside a closure body: what holds where it returns early.
    pub exits: Option<State>,
    /// What a `match` or value block evaluates to.
    pub values: HashMap<ExprId, Vec<Origin>>,
    pub found: Summary,
}

impl Frame {
    /// `break`/`continue` that crosses `levels` further loops.
    pub(super) fn jump(&mut self, levels: u32, is_continue: bool, st: &State) {
        match levels {
            0 if is_continue => self.continues.merge(st.clone()),
            0 => self.breaks.merge(st.clone()),
            _ => self.far_jumps.push((levels, is_continue, st.clone())),
        }
    }

    /// The walk left one loop: its far jumps are one loop closer to their target.
    pub(super) fn arrive(&mut self, far: Vec<(u32, bool, State)>) {
        for (levels, is_continue, state) in far {
            self.jump(levels - 1, is_continue, &state);
        }
    }
}

/// `#1.buf` -> `(1, ".buf")`.
pub(super) fn parameter_of(owner: &str) -> Option<(usize, &str)> {
    let rest = owner.strip_prefix('#')?;
    let end = rest.find('.').unwrap_or(rest.len());
    Some((rest[..end].parse().ok()?, &rest[end..]))
}

impl Flow<'_> {
    pub(super) fn summary(&mut self, name: &str) -> Rc<Summary> {
        if let Some(known) = self.memo.get(name) {
            return known.clone();
        }
        // A call back into its own group finds this empty entry: it adds nothing new.
        self.memo.insert(name.to_string(), Rc::new(Summary::default()));
        let found = match self.funcs.get(name) {
            Some(&f) if f.passed() => Rc::new(Summary::stored(f)),
            Some(&f) if crate::moveonly::puts_bits(name) => Rc::new(Summary::raw_put(f.span)),
            Some(&f) if !crate::escape::has_allow_escape(f) => Rc::new(self.analyze(f)),
            _ => return Rc::new(Summary::default()),
        };
        recheck::note(Topic::Views, name, || found.as_bytes());
        self.memo.insert(name.to_string(), found.clone());
        found
    }

    fn analyze(&mut self, f: &FnDecl) -> Summary {
        let outer = std::mem::take(&mut self.frame);
        let sig = self.ty.fns.get(&f.name);
        let types: Vec<_> = sig.map(|s| s.params.clone()).unwrap_or_default();
        self.frame.raw = sig.map(|s| self.ty.raw_roots(&types, &s.ret)).unwrap_or_default();
        let mut st = State::default();
        for (i, p) in f.params.iter().enumerate() {
            let ty = types.get(i);
            self.frame.params.push(p.name.clone());
            self.frame.pointer.push(ty.is_some_and(|t| t.is_ptr()));
            // An address passed in as a number is `unsafe`'s business (`rt.ptr_of`).
            if ty.is_none_or(|t| t.is_ptr() || self.ty.holds_view(t)) {
                let origin = Origin::new(format!("#{i}"), Target::Value, p.span);
                st.entries.push(Entry { name: p.name.clone(), origin });
            }
        }
        if !self.block(&f.body, &mut st) {
            self.leave(&st, f.body.end);
        }
        std::mem::replace(&mut self.frame, outer).found
    }
}
