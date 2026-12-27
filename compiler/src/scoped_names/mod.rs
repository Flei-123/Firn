// SPDX-License-Identifier: MPL-2.0
//! Module scope for the names the compiler keeps in program wide tables.
//!
//! Before anything parses, a name that two modules would share gets the name of
//! its module (`a__Kind`), and every reference is bound to one declaration:
//! `mod.Name`, then the file's own, then the only other one. Local values,
//! fields and members never refer to a declaration. A name without a clash
//! keeps its spelling, so symbols and messages of other programs do not move.
//! Twin of `lib/firnc1/scopednames.fi`.

mod decls;
mod roles;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};
use crate::modules::SourceFile;
use decls::{FileDecls, Kind};
use roles::Role;

thread_local! {
    /// (file, line, column) of every identifier that stands for a local value
    static LOCALS: RefCell<HashSet<(u32, u32, u32)>> = RefCell::new(HashSet::default());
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
    let decls: Vec<FileDecls> = streams.iter().map(|t| decls::read(t)).collect();
    let program = Program {
        aliases: decls.iter().zip(files).map(|(d, f)| alias_targets(files, f, d)).collect(),
        keeps_name: (0..files.len()).map(|i| modules[i].is_empty() || library[i]).collect(),
        modules,
        decls,
    };
    let clashing = program.clashing_names();
    LOCALS.with(|l| l.borrow_mut().clear());
    for (file, stream) in streams.iter_mut().enumerate() {
        let roles = roles::roles(stream);
        remember_locals(stream, &roles);
        program.rewrite(file, stream, &roles, &clashing);
    }
}

fn remember_locals(toks: &[Token], roles: &[Role]) {
    LOCALS.with(|l| {
        let mut set = l.borrow_mut();
        for (t, _) in toks.iter().zip(roles).filter(|(_, r)| **r == Role::Local) {
            set.insert((t.span.file, t.span.line, t.span.col));
        }
    });
}

fn alias_targets(files: &[SourceFile], file: &SourceFile, decls: &FileDecls) -> HashMap<String, usize> {
    let canonical = |p: &PathBuf| crate::module_names::canonical(p);
    let mut out = HashMap::default();
    for (alias, dotted) in &decls.imports {
        let Some((_, path)) = file.imports.iter().find(|(d, _)| d == dotted) else { continue };
        let wanted = canonical(path);
        if let Some(i) = files.iter().position(|f| canonical(&f.path) == wanted) {
            out.insert(alias.clone(), i);
        }
    }
    out
}

/// One edit of a token stream: the identifier at `at` gets `name`, and the
/// `drop` tokens in front of it (`mod` and `.`) disappear.
struct Edit {
    at: usize,
    name: String,
    drop: usize,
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

    /// `alias . name` at `at`, with `name` a scoped declaration of that module.
    fn qualified(&self, file: usize, toks: &[Token], roles: &[Role], at: usize, clashing: &HashSet<String>) -> Option<Edit> {
        if at < 2 || toks[at - 1].kind != TokKind::Dot || roles[at - 2] != Role::Plain {
            return None;
        }
        let name = roles::ident_at(toks, at)?;
        let target = *self.aliases[file].get(roles::ident_at(toks, at - 2)?)?;
        let kind = *self.decls[target].scoped.get(name)?;
        let unique = self.unique(target, name, clashing);
        match kind {
            // generic functions and structs keep `mod.`: `modules.rs` checks the export there
            Kind::GenericFn => Some(Edit { at, name: unique, drop: 0 }),
            Kind::Type if is_generic_use(toks, at) => Some(Edit { at, name: unique, drop: 0 }),
            Kind::Type if self.decls[target].exported(name) => Some(Edit { at, name: unique, drop: 2 }),
            Kind::Type => None,
        }
    }

    fn bare(&self, file: usize, toks: &[Token], at: usize, clashing: &HashSet<String>) -> Option<Edit> {
        let name = roles::ident_at(toks, at)?;
        let own = &self.decls[file];
        let owner = if own.scoped.contains_key(name) {
            file
        } else if own.plain.contains(name) {
            return None;
        } else {
            self.only_owner(name)?
        };
        let unique = self.unique(owner, name, clashing);
        (unique != name).then_some(Edit { at, name: unique, drop: 0 })
    }

    fn rewrite(&self, file: usize, stream: &mut Rc<Vec<Token>>, roles: &[Role], clashing: &HashSet<String>) {
        let edits: Vec<Edit> = (0..stream.len())
            .filter_map(|i| match roles[i] {
                Role::Plain => self.bare(file, stream, i, clashing),
                Role::Member => self.qualified(file, stream, roles, i, clashing),
                Role::Local => None,
            })
            .collect();
        if edits.is_empty() {
            return;
        }
        let toks = Rc::make_mut(stream);
        // back to front: dropping tokens must not move the edits still to come
        for e in edits.into_iter().rev() {
            toks[e.at].kind = TokKind::Ident(e.name);
            toks[e.at].span = widened(toks[e.at - e.drop].span, toks[e.at].span);
            toks.drain(e.at - e.drop..e.at);
        }
    }
}

fn widened(from: Span, to: Span) -> Span {
    if from.line != to.line {
        return to;
    }
    Span { len: to.col + to.len - from.col, col: from.col, ..to }
}

/// `mod.Box[..]`: a generic struct, which the parser reads together with `mod.`.
fn is_generic_use(toks: &[Token], at: usize) -> bool {
    matches!(toks.get(at + 1).map(|t| &t.kind), Some(TokKind::LBracket))
}
