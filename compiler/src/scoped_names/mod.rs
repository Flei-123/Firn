// SPDX-License-Identifier: MPL-2.0
//! Module scope for the names the compiler keeps in program wide tables.
//!
//! Before anything parses, a name that two modules would share gets the name of
//! its module (`a__Kind`), and every reference is bound to one declaration:
//! `mod.Name`, then the file's own, then the only other one. Local values,
//! fields and members never refer to a declaration. A name without a clash
//! keeps its spelling, so symbols and messages of other programs do not move.
//! Twin of `lib/firnc1/scopednames.fi`.

mod binding;
mod decls;
mod roles;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::lexer::Token;
use crate::modules::SourceFile;
use binding::{FileScope, Member};
use decls::{FileDecls, Kind};
use roles::Role;

thread_local! {
    /// (file, line, column) of every identifier that stands for a local value
    static LOCALS: RefCell<HashSet<(u32, u32, u32)>> = RefCell::new(HashSet::default());
    static SCOPES: RefCell<HashMap<u32, FileScope>> = RefCell::new(HashMap::default());
}

/// Does the identifier at `span` stand for a local value? Then no generic
/// template of the same name may claim the `[` behind it.
pub(crate) fn is_local_value(span: Span) -> bool {
    LOCALS.with(|l| l.borrow().contains(&(span.file, span.line, span.col)))
}

struct Program<'a> {
    decls: Vec<FileDecls>,
    /// internal module name per file
    modules: &'a [String],
    /// root file, runtime and libraries keep the bare spelling
    keeps_name: Vec<bool>,
    /// import alias -> file index, per file
    aliases: Vec<HashMap<String, usize>>,
}

pub(crate) fn apply(files: &[SourceFile], modules: &[String], library: &[bool], streams: &mut [Rc<Vec<Token>>]) {
    let decls: Vec<FileDecls> = files.iter().zip(&*streams).map(|(f, t)| decls::read(f.id, t)).collect();
    let numbers = files.iter().enumerate().map(|(i, f)| (crate::disk::canonical(&f.path), i)).collect();
    let program = Program {
        aliases: decls.iter().zip(files).map(|(d, f)| alias_targets(&numbers, f, d)).collect(),
        keeps_name: (0..files.len()).map(|i| modules[i].is_empty() || library[i]).collect(),
        modules,
        decls,
    };
    let clashing = program.clashing_names();
    LOCALS.with(|l| l.borrow_mut().clear());
    SCOPES.with(|s| s.borrow_mut().clear());
    for (file, stream) in streams.iter_mut().enumerate() {
        let found = roles::scan(stream, &HashSet::default());
        remember_locals(stream, &found.roles);
        let mut scope = program.scope_of(file, &clashing);
        scope.fstrings = found.fstrings;
        if !scope.bare.is_empty() || !scope.members.is_empty() {
            scope.rewrite(Rc::make_mut(stream), &found.roles);
        }
        SCOPES.with(|s| s.borrow_mut().insert(files[file].id, scope));
    }
}

/// The same binding for the tokens of an f-string hole, lexed while parsing;
/// `string` is the span of the f-string.
pub(crate) fn rewrite_fragment(string: Span, toks: &mut Vec<Token>) {
    SCOPES.with(|s| {
        let scopes = s.borrow();
        let Some(scope) = scopes.get(&string.file) else { return };
        let outer = scope.fstrings.get(&(string.line, string.col)).cloned().unwrap_or_default();
        let roles = roles::scan(toks, &outer).roles;
        remember_locals(toks, &roles);
        scope.rewrite(toks, &roles);
    });
}

fn remember_locals(toks: &[Token], roles: &[Role]) {
    LOCALS.with(|l| {
        let mut set = l.borrow_mut();
        for (t, _) in toks.iter().zip(roles).filter(|(_, r)| **r == Role::Local) {
            set.insert((t.span.file, t.span.line, t.span.col));
        }
    });
}

fn alias_targets(numbers: &HashMap<PathBuf, usize>, file: &SourceFile, decls: &FileDecls) -> HashMap<String, usize> {
    let target = |dotted: &str| {
        let (_, path) = file.imports.iter().find(|(d, _)| d == dotted)?;
        numbers.get(&crate::disk::canonical(path)).copied()
    };
    decls.imports.iter().filter_map(|(alias, dotted)| Some((alias.clone(), target(dotted)?))).collect()
}

impl Program<'_> {
    /// Names declared by two files where at least one declaration is scoped.
    fn clashing_names(&self) -> HashSet<String> {
        let mut seen: HashMap<&str, usize> = HashMap::default();
        for d in &self.decls {
            let names: HashSet<&str> = d.scoped.keys().chain(d.plain.iter()).map(String::as_str).collect();
            for n in names {
                *seen.entry(n).or_insert(0) += 1;
            }
        }
        self.decls
            .iter()
            .flat_map(|d| d.scoped.keys())
            .filter(|n| seen.get(n.as_str()).is_some_and(|c| *c > 1))
            .cloned()
            .collect()
    }

    /// The final spelling of the declaration `name` of file `file`.
    fn unique(&self, file: usize, name: &str, clashing: &HashSet<String>) -> String {
        if self.keeps_name[file] || !clashing.contains(name) {
            name.to_string()
        } else {
            format!("{}__{}", self.modules[file], name)
        }
    }

    /// The only file that declares `name` in a scoped kind.
    fn only_owner(&self, name: &str) -> Option<usize> {
        let mut owners = (0..self.decls.len()).filter(|i| self.decls[*i].scoped.contains_key(name));
        let first = owners.next()?;
        owners.next().is_none().then_some(first)
    }

    /// Among several declarers, the only one `file` imports. A module that is
    /// merely part of the program (an implicit std helper) must not make a
    /// bare name ambiguous.
    fn imported_owner(&self, file: usize, name: &str) -> Option<usize> {
        let mut owners = self.aliases[file]
            .values()
            .copied()
            .filter(|t| self.decls[*t].scoped.contains_key(name) && self.decls[*t].exported(name));
        let first = owners.next()?;
        owners.all(|other| other == first).then_some(first)
    }

    /// What the names written in `file` stand for.
    fn scope_of(&self, file: usize, clashing: &HashSet<String>) -> FileScope {
        let mut scope = FileScope::default();
        // a name without a clash keeps its spelling
        for name in clashing {
            if let Some(to) = self.bare_target(file, name, clashing) {
                scope.bare.insert(name.clone(), to);
            }
        }
        for (alias, target) in &self.aliases[file] {
            let decls = &self.decls[*target];
            for (name, kind) in &decls.scoped {
                let joins = *kind == Kind::Type && decls.exported(name);
                let unique = self.unique(*target, name, clashing);
                // nothing to do when the name keeps both its spelling and `alias.`
                if joins || unique != *name {
                    scope.members.insert((alias.clone(), name.clone()), Member { name: unique, joins });
                }
            }
        }
        scope
    }

    /// The final name of a bare `name` in `file`, if it is not the name itself:
    /// the file's own declaration, else the only one of another file, else the
    /// only imported one.
    fn bare_target(&self, file: usize, name: &str, clashing: &HashSet<String>) -> Option<String> {
        let own = &self.decls[file];
        let owner = if own.scoped.contains_key(name) {
            file
        } else if own.plain.contains(name) {
            return None;
        } else {
            self.only_owner(name).or_else(|| self.imported_owner(file, name))?
        };
        let unique = self.unique(owner, name, clashing);
        (unique != name).then_some(unique)
    }
}
