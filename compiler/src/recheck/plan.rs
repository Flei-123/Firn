// SPDX-License-Identifier: MPL-2.0
//! Which declarations take part in a partial check, and how.
//!
//! Types, constants, heads of methods and of generic functions always do. A
//! function joins with its head when an open one names it, and is open (with its
//! body) when it changed or when something it depends on did.

use super::edit::Full;
use super::instance;
use super::moves::{Moves, Start};
use super::names::{self, Files};
use super::session::{Found, FoundFunction, Partial, Topic, Wants, TOPICS};
use super::split::Kind;
use super::state::{Place, State};
use super::view::{Change, Edit, View};
use super::warnings::{self, Stored, Warning, GLOBAL_CHANGED};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};
use crate::sema_generic::Instantiation;
use std::rc::Rc;

/// More open functions than this are not faster than a full check.
const MOST_OPEN: usize = 1500;

pub(super) struct Plan {
    view: View,
    files: Files,
    /// functions of the state whose facts no longer count
    open: HashSet<u32>,
    /// they are no longer in the program
    gone: HashSet<u32>,
    /// declarations with everything they have
    whole: HashSet<Place>,
    /// functions with their head
    declared: HashSet<Place>,
    /// whole ones whose text was not searched for names yet
    unread: Vec<Place>,
    /// functions of the state by their declaration there
    by_home: HashMap<Place, Vec<u32>>,
    callers: Vec<Vec<u32>>,
}

impl Plan {
    pub fn new(state: Rc<State>, edits: HashMap<u32, Edit>) -> Result<Plan, Full> {
        let mut by_home: HashMap<Place, Vec<u32>> = HashMap::default();
        let mut callers = vec![Vec::new(); state.functions.len()];
        for (i, f) in state.functions.iter().enumerate() {
            if let Some(home) = f.home {
                by_home.entry(home).or_default().push(i as u32);
            }
            f.callees.iter().chain(&f.uses).for_each(|&c| callers[c as usize].push(i as u32));
        }
        let view = View { state, edits };
        let files = Files::new(&view).ok_or(DAMAGED)?;
        let mut plan = Plan {
            view,
            files,
            open: HashSet::default(),
            gone: HashSet::default(),
            whole: HashSet::default(),
            declared: HashSet::default(),
            unread: Vec::new(),
            by_home,
            callers,
        };
        plan.start()?;
        Ok(plan)
    }

    pub fn state(&self) -> &Rc<State> {
        &self.view.state
    }

    /// The declarations that changed, and those that name one whose head did.
    fn start(&mut self) -> Result<(), Full> {
        let mut renewed: HashSet<String> = HashSet::default();
        let mut changed: Vec<Place> = Vec::new();
        let mut gone: Vec<Place> = Vec::new();
        for (&file, edit) in &self.view.edits {
            for (i, change) in edit.changes.iter().enumerate().filter(|(_, c)| **c != Change::None) {
                changed.push(Place { file, item: i as u32 });
                if matches!(change, Change::Head | Change::New) {
                    let name = &edit.items[i].name;
                    renewed.insert(name.clone());
                    // two functions of one name are an error, so the other one has to be there
                    self.declared.extend(self.files.find(&self.view, file, None, name));
                }
            }
            let lost = edit.now.iter().enumerate().filter(|(_, now)| now.is_none());
            gone.extend(lost.map(|(i, _)| Place { file, item: i as u32 }));
        }
        for at in gone {
            renewed.insert(self.view.state.name(self.view.state.item(at)).to_string());
            self.gone.extend(self.by_home.get(&at).into_iter().flatten());
        }
        let implicit: Vec<u32> = self.gone.iter().flat_map(|&f| self.callers[f as usize].clone()).collect();
        implicit.into_iter().for_each(|f| self.open(f));
        changed.into_iter().for_each(|at| self.open_item(at));
        if !renewed.is_empty() {
            self.open_mentions(&renewed)?;
        }
        if let Some(main) = self.view.state.function("main") {
            self.declare_function(main as u32);
        }
        self.settle()
    }

    fn open_mentions(&mut self, renewed: &HashSet<String>) -> Result<(), Full> {
        for at in self.view.mentions(renewed).ok_or(DAMAGED)? {
            match self.view.kind(at) {
                Kind::Function | Kind::GenericFunction | Kind::Method => self.open_item(at),
                Kind::Static | Kind::Const => self.take_whole(at),
                _ => {}
            }
        }
        Ok(())
    }

    /// Everything that was made of the declaration `at` is checked again.
    fn open_item(&mut self, at: Place) {
        self.take_whole(at);
        let before = self.view.before(at);
        let functions = before.and_then(|b| self.by_home.get(&b)).cloned().unwrap_or_default();
        functions.into_iter().for_each(|f| self.open(f));
    }

    /// Functions that call each other share their facts, so a group is open as a whole.
    fn open(&mut self, function: u32) {
        if self.gone.contains(&function) || !self.open.insert(function) {
            return;
        }
        let home = self.view.state.functions[function as usize].home;
        if let Some(at) = home.and_then(|h| self.view.now(h)) {
            self.take_whole(at);
        }
        let group = self.view.state.group_of(function).to_vec();
        group.into_iter().for_each(|f| self.open(f));
        let callees = self.view.state.functions[function as usize].callees.clone();
        callees.into_iter().for_each(|f| self.declare_function(f));
    }

    fn take_whole(&mut self, at: Place) {
        if self.whole.insert(at) {
            self.unread.push(at);
        }
    }

    fn declare_function(&mut self, function: u32) {
        let home = self.view.state.functions[function as usize].home;
        if let Some(at) = home.and_then(|h| self.view.now(h)).filter(|&at| self.view.kind(at) == Kind::Function) {
            self.join(at);
        }
    }

    /// Declares what the open declarations name.
    fn settle(&mut self) -> Result<(), Full> {
        while let Some(at) = self.unread.pop() {
            let mut toks = Vec::new();
            self.view.head(at, &mut toks).ok_or(DAMAGED)?;
            self.view.body(at, &mut toks).ok_or(DAMAGED)?;
            let mut found = Vec::new();
            names::each(&toks, &mut |module, name| found.extend(self.files.find(&self.view, at.file, module, name)));
            found.into_iter().for_each(|named| self.join(named));
        }
        match self.open.len() <= MOST_OPEN {
            true => Ok(()),
            false => Err("too many functions depend on the change"),
        }
    }

    /// A declaration that is left out otherwise takes part.
    fn join(&mut self, at: Place) {
        if self.view.kind(at) == Kind::Const {
            self.take_whole(at);
        } else if !self.whole.contains(&at) {
            self.declared.insert(at);
        }
    }

    /// Adds what a run asked for. Did that change anything?
    pub fn grant(&mut self, wants: &Wants) -> Result<bool, Full> {
        if let Some(why) = wants.full {
            return Err(why);
        }
        let size = self.size();
        let state = self.view.state.clone();
        let number = |name: &String| state.function(name).map(|f| f as u32);
        for f in wants.functions.iter().filter_map(number) {
            self.declare_function(f);
        }
        for (file, name) in &wants.names {
            for at in self.files.find(&self.view, *file, None, name) {
                self.join(at);
            }
        }
        for f in wants.bodies.iter().filter_map(number) {
            self.open_unseen(f);
        }
        for span in &wants.templates {
            let at = self.view.at(*span).ok_or("a template without a declaration")?;
            self.take_whole(at);
        }
        self.settle()?;
        Ok(self.size() != size)
    }

    /// Opens a function that no code reached so far, and what it reaches: one round for a whole
    /// tree of calls instead of one per level.
    fn open_unseen(&mut self, function: u32) {
        let mut stack = vec![function];
        while let Some(f) = stack.pop() {
            if self.open.contains(&f) {
                continue;
            }
            self.open(f);
            let state = &self.view.state;
            let unseen = |c: &&u32| state.fact(**c as usize, Topic::Lowered).is_none();
            stack.extend(state.functions[f as usize].callees.iter().filter(unseen));
        }
    }

    fn size(&self) -> (usize, usize, usize) {
        (self.open.len(), self.whole.len(), self.declared.len())
    }

    /// Opens whoever depends on a fact that is different now. Did that change anything?
    pub fn spread(&mut self, found: &Found) -> Result<bool, Full> {
        let size = self.size();
        let state = self.view.state.clone();
        for f in found.functions.iter().filter(|f| f.open) {
            let Some(i) = state.function(&f.name) else { continue };
            let is_same = |topic: &Topic| {
                let new = found.facts.get(&(*topic, f.name.clone())).map(Vec::as_slice);
                match topic {
                    Topic::Lowered => true,
                    // a caller only notes that there is something to follow
                    Topic::Steps => new.is_some() == state.fact(i, *topic).is_some(),
                    _ => new == state.fact(i, *topic),
                }
            };
            if !TOPICS.iter().all(is_same) {
                self.callers[i].clone().into_iter().for_each(|c| self.open(c));
            }
        }
        for f in super::cycles::to_open(&state, found, &self.open) {
            self.open(f);
        }
        self.settle()?;
        Ok(self.size() != size)
    }

    // ------------------------------------------------------------ The reduced program

    /// The tokens of a file for this run, and which names it lacks.
    pub fn tokens(&self, file: u32) -> Option<(Vec<Token>, HashSet<String>)> {
        if let Some(edit) = self.view.edits.get(&file).filter(|e| e.is_broken) {
            return Some((edit.toks.to_vec(), HashSet::default()));
        }
        let mut out = Vec::new();
        let mut left_out = HashSet::default();
        for at in self.view.places(file) {
            match self.part(at) {
                Part::Whole => {
                    self.view.head(at, &mut out)?;
                    self.view.body(at, &mut out)?;
                }
                Part::Head => {
                    self.view.head(at, &mut out)?;
                    if self.view.has_body(at) {
                        push_generated(TokKind::PassedBody, &mut out);
                    }
                }
                Part::Nothing => {
                    left_out.insert(self.view.name(at).to_string());
                }
            }
            if self.view.kind(at).ends_open() {
                push_generated(TokKind::Semi, &mut out);
            }
        }
        out.push(self.view.end_of_file(file));
        Some((out, left_out))
    }

    fn part(&self, at: Place) -> Part {
        if self.whole.contains(&at) || self.view.is_evaluated(at) {
            return Part::Whole;
        }
        match self.view.kind(at) {
            Kind::Function if self.declared.contains(&at) || self.view.is_pinned(at) => Part::Head,
            Kind::Function => Part::Nothing,
            Kind::GenericFunction | Kind::Method | Kind::Static => Part::Head,
            Kind::Const if self.view.is_long(at) && !self.view.is_pinned(at) => Part::Nothing,
            _ => Part::Whole,
        }
    }

    pub fn partial(&self, left_out: Vec<HashSet<String>>) -> Partial {
        let state = &self.view.state;
        let names = |of: &HashSet<u32>| of.iter().map(|&f| state.function_name(f as usize).to_string()).collect();
        Partial { state: state.clone(), open: names(&self.open), gone: names(&self.gone), left_out, instances: self.instances() }
    }

    fn instances(&self) -> Vec<(String, Instantiation)> {
        let state = &self.view.state;
        let mut open: Vec<u32> = self.open.iter().copied().collect();
        open.sort_unstable_by_key(|&f| state.functions[f as usize].order);
        let mut known = HashSet::default();
        let made_for = |f: u32| instance::from_bytes(state.fact(f as usize, Topic::Instance)?);
        open.into_iter().filter_map(made_for).filter(|(mangled, _)| known.insert(mangled.clone())).collect()
    }

    /// Did the last run look at everything that is open? If not, its silence would mean nothing.
    pub fn is_covered(&self, found: &Found, errors: bool) -> Result<(), Full> {
        let state = &self.view.state;
        if errors && self.open.iter().any(|&f| self.may_be_gone(f) && (found.functions.is_empty() || is_drop(state.function_name(f as usize)))) {
            return Err("an instance with an error may no longer be part of the program");
        }
        if errors && found.functions.is_empty() {
            return Ok(()); // stopped in front of the type check
        }
        let removed = crate::lazy_methods::removed();
        let mut looked_at: HashSet<&str> = found.functions.iter().filter(|f| f.open).map(|f| f.name.as_str()).collect();
        looked_at.extend(removed.iter().map(String::as_str));
        match self.open.iter().all(|&f| looked_at.contains(state.function_name(f as usize))) {
            true => Ok(()),
            false => Err("a function that changed is not part of the run"),
        }
    }

    /// The warnings of the whole program: those of the run and the stored ones it did not look for.
    pub fn warnings(&self, found: &Found, errors: bool) -> Result<Vec<Warning>, Full> {
        let state = &self.view.state;
        if errors && !state.warnings.is_empty() {
            return Err("an error decides which warnings a full check gets to");
        }
        if state.warnings.iter().any(|w| self.comes_with_use(w)) && self.lost_a_use(found) {
            return Err("a function with a warning may no longer be part of the program");
        }
        let mut out = found.warnings.clone();
        for w in &state.warnings {
            let Some(now) = self.view.now(w.home) else { continue };
            match (self.is_renewed(w.home, now), w.is_global) {
                (true, true) => return Err(GLOBAL_CHANGED),
                (true, false) => {}
                (false, _) => out.push(w.at_line(self.view.line(now))),
            }
        }
        warnings::sort(&mut out);
        Ok(out)
    }

    /// Did the run check everything that is made of this declaration?
    fn is_renewed(&self, before: Place, now: Place) -> bool {
        let made = self.by_home.get(&before).map_or(&[][..], Vec::as_slice);
        self.whole.contains(&now) && made.iter().all(|f| self.open.contains(f))
    }

    /// Is the warning in a template or in something else that only counts while it is used?
    fn comes_with_use(&self, w: &Stored) -> bool {
        let state = &self.view.state;
        let is_optional = |&f: &u32| state.functions[f as usize].is_lazy || state.fact(f as usize, Topic::Instance).is_some();
        self.by_home.get(&w.home).is_some_and(|made| made.iter().any(is_optional))
    }

    fn lost_a_use(&self, found: &Found) -> bool {
        let state = &self.view.state;
        let used: HashMap<&str, HashSet<&str>> = found.functions.iter().filter(|f| f.open).map(|f| (f.name.as_str(), used_by(found, f))).collect();
        self.open.iter().chain(&self.gone).any(|&f| {
            let f = &state.functions[f as usize];
            let now = used.get(state.function_name_of(f));
            f.callees.iter().chain(&f.uses).any(|&c| now.is_none_or(|now| !now.contains(state.function_name(c as usize))))
        })
    }

    /// Did an open function stop using an instance of a generic that nobody else is known to use?
    pub fn lost_an_instance(&self, found: &Found) -> bool {
        let state = &self.view.state;
        let used: HashSet<&str> = found.functions.iter().filter(|f| f.open).flat_map(|f| used_by(found, f)).collect();
        self.open.iter().chain(&self.gone).any(|&f| {
            let f = &state.functions[f as usize];
            f.callees.iter().chain(&f.uses).any(|&c| self.may_be_gone(c) && !used.contains(state.function_name(c as usize)))
        })
    }

    /// What a build that keeps the translation of the other functions cannot follow.
    pub fn builds(&self) -> Result<(), Full> {
        for edit in self.view.edits.values() {
            for (item, change) in edit.items.iter().zip(&edit.changes) {
                match (item.kind, change) {
                    (_, Change::New) => return Err("a declaration is new"),
                    (Kind::Function | Kind::GenericFunction | Kind::Method, _) | (_, Change::None) => {}
                    _ => return Err("a declaration other than a function changed"),
                }
            }
        }
        Ok(())
    }

    pub fn is_gone(&self, function: u32) -> bool {
        self.gone.contains(&function)
    }

    pub fn is_edited(&self, file: u32) -> bool {
        self.view.edits.contains_key(&file)
    }

    /// Where the declarations of the edited files were and are.
    pub fn moves(&self) -> Moves {
        let state = &self.view.state;
        let of_file = |&file: &u32| {
            let items = state.files[file as usize].items.iter().enumerate();
            let now = |i: usize| Some(self.view.line(self.view.now(Place { file, item: i as u32 })?));
            (file, items.map(|(i, item)| Start { line: item.line, col: item.col, now: now(i) }).collect())
        };
        Moves { files: self.view.edits.keys().map(of_file).collect() }
    }

    /// Where a line of the declaration `home` is now; `None` if it is gone.
    pub fn line_in(&self, home: Place, line: u32) -> Option<u32> {
        let now = self.view.line(self.view.now(home)?);
        Some(now + (line - self.view.state.item(home).line))
    }

    /// An instance the run made because the last full one had it, although no unchanged function uses it.
    fn may_be_gone(&self, function: u32) -> bool {
        let is_unchanged = |c: &u32| !self.open.contains(c) && !self.gone.contains(c);
        self.view.state.fact(function as usize, Topic::Instance).is_some() && !self.callers[function as usize].iter().any(is_unchanged)
    }

    /// Treats a function as if it had changed.
    pub fn suspect(&mut self, function: u32) -> Result<(), Full> {
        self.open(function);
        self.settle()
    }

    /// Does a file have syntax errors?
    pub fn is_broken(&self) -> bool {
        self.view.edits.values().any(|e| e.is_broken)
    }

    pub fn open_count(&self) -> usize {
        self.open.len()
    }
}

fn used_by<'a>(found: &'a Found, f: &FoundFunction) -> HashSet<&'a str> {
    f.callees.iter().chain(&f.uses).map(|&c| found.functions[c as usize].name.as_str()).collect()
}

/// The compiler calls it, so nothing in the source has to.
fn is_drop(function: &str) -> bool {
    function.ends_with("__drop")
}

/// At the place of the last token.
fn push_generated(kind: TokKind, out: &mut Vec<Token>) {
    let span = out.last().map_or_else(Span::none, |t| t.span);
    out.push(Token { kind, span, char_literal: false });
}

const DAMAGED: Full = "the stored state is damaged";

enum Part {
    Whole,
    Head,
    Nothing,
}
