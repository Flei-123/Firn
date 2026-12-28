// SPDX-License-Identifier: MPL-2.0
//! What the front end tells `recheck/` while it runs, and what it may ask.
//!
//! A full run notes per function what its callers need to know. A partial run
//! gets those notes for every function whose body it leaves out, and says which
//! bodies and names it needs after all; the driver then adds them and starts over.

use super::state::State;
use super::warnings::{self, Warning};
use crate::ast::{FnDecl, Program};
use crate::callgraph::CallGraph;
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::sema_generic::Instantiation;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What an analysis knows about a function. A result that says "nothing special" is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum Topic {
    /// `closure_escape`: which `fn(..)` parameters leave the function
    Callbacks,
    /// `escape`: where each parameter ends up
    Escape,
    /// `sendcheck`: parameters that reach another thread
    Sends,
    /// the same for raw pointers
    RawSends,
    /// `borrowcheck`: parameters whose buffer is freed or moved
    Ends,
    /// `borrowcheck`: what the result and the arguments look into afterwards
    Views,
    /// `race`: what it does with watched statics, locks and threads
    Steps,
    /// the lowering translated it
    Lowered,
    /// `printany`: a print wrapper, its argument may have any type
    Prints,
    /// `mono`: the instance of a generic that it belongs to (`instance.rs`)
    Instance,
}

pub(super) const TOPICS: [Topic; 10] = [
    Topic::Callbacks,
    Topic::Escape,
    Topic::Sends,
    Topic::RawSends,
    Topic::Ends,
    Topic::Views,
    Topic::Steps,
    Topic::Lowered,
    Topic::Prints,
    Topic::Instance,
];

/// What is known before the type check.
const EARLY: [Topic; 3] = [Topic::Callbacks, Topic::Prints, Topic::Instance];

pub(super) type Facts = HashMap<(Topic, String), Vec<u8>>;

pub(super) struct FoundFunction {
    pub name: String,
    /// where its declaration starts, for an instance that of the template
    pub span: Span,
    pub arity: usize,
    pub open: bool,
    /// made from a template; counts only while something uses it (`lazy_methods`)
    pub is_lazy: bool,
    pub callees: Vec<u32>,
    /// used without a plain call: as a value, by an operator
    pub uses: Vec<u32>,
}

/// Everything a run found out.
#[derive(Default)]
pub(super) struct Found {
    pub functions: Vec<FoundFunction>,
    pub facts: Facts,
    /// no file had a syntax error
    pub is_parsed: bool,
    /// held back until the front end is done
    pub warnings: Vec<Warning>,
    /// messages of those that an analysis of the whole program gave
    pub global_warnings: HashSet<String>,
}

/// What a partial run needs on top of what it was given.
#[derive(Default)]
pub(super) struct Wants {
    /// functions of the last full run whose declaration is missing
    pub functions: HashSet<String>,
    /// a name a file declares: (file, name)
    pub names: HashSet<(u32, String)>,
    /// functions whose body is needed
    pub bodies: HashSet<String>,
    /// generic templates whose body is needed, by the start of the declaration
    pub templates: Vec<Span>,
    /// why only a full run can answer
    pub full: Option<&'static str>,
    /// why a message of this run could be worded differently than that of a full one
    pub doubt: Option<&'static str>,
}

impl Wants {
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty() && self.names.is_empty() && self.bodies.is_empty() && self.templates.is_empty()
    }
}

/// What a partial run was given.
pub(super) struct Partial {
    pub state: Rc<State>,
    /// functions whose stored facts no longer count
    pub open: HashSet<String>,
    /// functions that are no longer part of the program
    pub gone: HashSet<String>,
    /// per file: names of declarations that are not part of the reduced text
    pub left_out: Vec<HashSet<String>>,
    /// open instances of generics; whoever uses them is not here to ask for them
    pub instances: Vec<(String, Instantiation)>,
}

impl Partial {
    /// Did the last full run have this function, and is it still there?
    fn knows(&self, function: &str) -> bool {
        self.state.function(function).is_some() && !self.gone.contains(function)
    }
}

#[derive(Default)]
struct Session {
    partial: Option<Partial>,
    found: Found,
    wants: Wants,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
    static NOTING: Cell<bool> = const { Cell::new(false) };
    static PARTIAL: Cell<bool> = const { Cell::new(false) };
    static HOLDING: Cell<bool> = const { Cell::new(false) };
}

fn with<T>(f: impl FnOnce(&mut Session) -> T) -> T {
    SESSION.with(|s| f(&mut s.borrow_mut()))
}

pub(super) fn begin(partial: Option<Partial>) {
    PARTIAL.set(partial.is_some());
    NOTING.set(true);
    with(|s| *s = Session { partial, ..Session::default() });
}

pub(super) fn end() -> (Found, Wants) {
    PARTIAL.set(false);
    NOTING.set(false);
    let session = with(std::mem::take);
    (session.found, session.wants)
}

/// Does somebody want to know what this run finds out?
pub(crate) fn noting() -> bool {
    NOTING.get()
}

/// Does this run see only a part of the program?
pub(crate) fn partial() -> bool {
    PARTIAL.get()
}

pub(crate) fn parsed() {
    with(|s| s.found.is_parsed = true);
}

/// From here to `held_warnings` nothing is printed: a full check shows its warnings in the
/// order of the source, because a partial one has no other order to put them in.
pub(crate) fn hold_warnings() {
    HOLDING.set(true);
}

pub(crate) fn held_warnings() -> Vec<Warning> {
    HOLDING.set(false);
    with(|s| {
        warnings::sort(&mut s.found.warnings);
        s.found.warnings.clone()
    })
}

/// The warnings of a partial run come out when it is the last one.
pub(crate) fn keep_warning(span: Span, msg: &str) -> bool {
    let is_kept = partial() || HOLDING.get();
    if is_kept {
        with(|s| s.found.warnings.push((span, msg.to_string())));
    }
    is_kept
}

/// An analysis of the whole program is about to give this warning.
pub(crate) fn note_global_warning(msg: &str) {
    with(|s| s.found.global_warnings.insert(msg.to_string()));
}

/// Did the last full run give such a warning?
pub(crate) fn had_global_warning() -> bool {
    with(|s| s.partial.as_ref().is_some_and(|p| p.state.warnings.iter().any(|w| w.is_global)))
}

/// The type check starts (again): only what its last run finds out counts.
pub(crate) fn check_starts() {
    if noting() {
        with(|s| s.found.facts.retain(|(topic, _), _| EARLY.contains(topic)));
    }
}

/// Remembers what the callers of `function` have to know.
pub(crate) fn note(topic: Topic, function: &str, fact: impl FnOnce() -> Vec<u8>) {
    if !noting() {
        return;
    }
    let fact = fact();
    if !fact.is_empty() {
        with(|s| s.found.facts.insert((topic, function.to_string()), fact));
    }
}

/// What the last full run found out about a function whose body is left out here.
pub(crate) fn fact(topic: Topic, function: &str) -> Vec<u8> {
    let read = |s: &mut Session| {
        let state = &s.partial.as_ref()?.state;
        Some(state.fact(state.function(function)?, topic)?.to_vec())
    };
    with(read).unwrap_or_default()
}

/// `fact` for a declaration: a function whose body is here has to be looked at instead.
pub(crate) fn fact_of(topic: Topic, f: &FnDecl) -> Vec<u8> {
    if f.passed() {
        fact(topic, &f.name)
    } else {
        Vec::new()
    }
}

/// The functions of the checked program and their calls.
pub(crate) fn note_functions(prog: &Program, calls: &CallGraph) {
    if !noting() {
        return;
    }
    let functions = prog.funcs.iter().zip(&calls.callees).map(|(f, callees)| FoundFunction {
        name: f.name.clone(),
        span: f.span,
        arity: f.params.len(),
        open: f.has_body(),
        is_lazy: crate::lazy_methods::is_instance(&f.name),
        callees: callees.iter().map(|&c| c as u32).collect(),
        uses: Vec::new(),
    });
    let functions = functions.collect();
    with(|s| s.found.functions = functions);
}

/// Everything the type check saw a function use: (user, used).
pub(crate) fn note_uses(uses: &[(String, String)]) {
    if !noting() || partial() {
        return;
    }
    with(|s| {
        let functions = &mut s.found.functions;
        let numbers: HashMap<&str, u32> = functions.iter().enumerate().map(|(i, f)| (f.name.as_str(), i as u32)).collect();
        let number = |name: &str| numbers.get(name).copied();
        let known: Vec<(u32, u32)> = uses.iter().filter_map(|(a, b)| Some((number(a)?, number(b)?))).collect();
        for (user, used) in known {
            let user = &mut functions[user as usize];
            if !user.callees.contains(&used) && !user.uses.contains(&used) {
                user.uses.push(used);
            }
        }
    });
}

/// `function` is made for the instance `mangled` of a generic.
pub(crate) fn note_instance(function: &str, mangled: &str, inst: &Instantiation) {
    note(Topic::Instance, function, || super::instance::as_bytes(mangled, inst));
}

/// Instances this run has to make although nothing in it asks for them.
pub(crate) fn wanted_instances() -> Vec<(String, Instantiation)> {
    with(|s| s.partial.as_ref().map(|p| p.instances.clone()).unwrap_or_default())
}

/// Puts functions into the order of the last full run, and with them the messages about them.
/// A new one stays behind the one in front of it.
pub(crate) fn sort_functions(functions: &mut [FnDecl]) {
    let state = with(|s| s.partial.as_ref().map(|p| p.state.clone()));
    let Some(state) = state else { return };
    let mut last = 0;
    let places: HashMap<String, u32> = functions
        .iter()
        .map(|f| {
            last = state.function(&f.name).map_or(last, |i| state.functions[i].order);
            (f.name.clone(), last)
        })
        .collect();
    functions.sort_by_key(|f| places[&f.name]);
}

/// The functions whose bodies this run leaves out: name, `is_lazy`, what they use.
pub(crate) fn each_passed_function(mut look: impl FnMut(&str, bool, &[&str])) {
    let read = |s: &mut Session| s.partial.as_ref().map(|p| (p.state.clone(), p.open.clone(), p.gone.clone()));
    let Some((state, open, gone)) = with(read) else { return };
    for (i, f) in state.functions.iter().enumerate() {
        let name = state.function_name(i);
        if !open.contains(name) && !gone.contains(name) {
            let used: Vec<&str> = f.callees.iter().chain(&f.uses).map(|&u| state.function_name(u as usize)).collect();
            look(name, f.is_lazy, &used);
        }
    }
}

/// Passed this function the last full run, and did nothing it depends on change?
pub(crate) fn passed(function: &str) -> bool {
    partial()
        && with(|s| s.partial.as_ref().is_some_and(|p| p.knows(function) && !p.open.contains(function)))
}

/// A lookup found no function of this name. Is that only because it was left out?
pub(crate) fn missed_function(name: &str) {
    if partial() {
        with(|s| {
            if s.partial.as_ref().is_some_and(|p| p.knows(name)) {
                s.wants.functions.insert(name.to_string());
            }
        });
    }
}

/// File number `file` declares no `name`. Is that only because it was left out?
pub(crate) fn missed_name(file: u32, name: &str) {
    if partial() {
        with(|s| {
            let left_out = s.partial.as_ref().and_then(|p| p.left_out.get(file as usize));
            if left_out.is_some_and(|names| names.contains(name)) {
                s.wants.names.insert((file, name.to_string()));
            }
        });
    }
}

/// Names file number `file` declares although they are not in its reduced text.
pub(crate) fn left_out(file: u32) -> HashSet<String> {
    let names = |s: &mut Session| s.partial.as_ref()?.left_out.get(file as usize).cloned();
    with(names).unwrap_or_default()
}

/// The body of `function` is needed here, not only its declaration.
pub(crate) fn want_body(function: &str) {
    if partial() {
        with(|s| s.wants.bodies.insert(function.to_string()));
    }
}

/// The body of the generic template declared at `span` is needed.
pub(crate) fn want_template(span: Span) {
    if partial() {
        with(|s| s.wants.templates.push(span));
    }
}

/// Did the last full run translate this function?
pub(crate) fn was_lowered(function: &str) -> bool {
    partial() && !fact(Topic::Lowered, function).is_empty()
}

/// The lowering refers to a function without a body here. One that no code reached so far
/// was never translated, so its body has to come along.
pub(crate) fn reached(function: &str) {
    if passed(function) && !was_lowered(function) {
        want_body(function);
    }
}

/// Only a full run can answer.
pub(crate) fn want_full(why: &'static str) {
    if partial() {
        with(|s| s.wants.full = s.wants.full.or(Some(why)));
    }
}

/// The run goes on, but its messages may differ from those of a full run.
pub(crate) fn doubt(why: &'static str) {
    if partial() {
        with(|s| s.wants.doubt = s.wants.doubt.or(Some(why)));
    }
}

/// Every function of the last full run: name, number of parameters, its facts.
pub(crate) fn each_other_function(mut look: impl FnMut(&str, usize, &dyn Fn(Topic) -> Vec<u8>)) {
    let state = with(|s| s.partial.as_ref().map(|p| p.state.clone()));
    let Some(state) = state else { return };
    for (i, f) in state.functions.iter().enumerate() {
        look(state.function_name(i), f.arity, &|topic| state.fact(i, topic).unwrap_or_default().to_vec());
    }
}

/// Names of functions the program has beside those of this run, for suggestions.
pub(crate) fn other_functions() -> Vec<String> {
    if !partial() {
        return Vec::new();
    }
    let names = |p: &Partial| {
        let mut names = p.state.function_names();
        names.retain(|n| !p.gone.contains(n));
        names
    };
    with(|s| s.partial.as_ref().map(names).unwrap_or_default())
}
