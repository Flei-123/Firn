// SPDX-License-Identifier: MPL-2.0
//! Puts the renewed functions into the kept program, so that the result is
//! what the front end would have made of the whole edited program.

use super::kept::{Functions, Kept};
use super::tables::{self, Tables};
use crate::fir::{Func, Loc, Module, Op};
use crate::fx::{HashMap, HashSet};
use crate::panic_table;
use crate::recheck::{Moves, Renewed};
use crate::{dwarf, fnval, frontend, gc, prune, statics, Options};

type Full = &'static str;

const DAMAGED: Full = "the kept program is damaged";
const CLOSURE: &str = "__closure#";

/// The compiler numbers closures over the whole program, and they follow all other functions.
fn is_closure(name: &str) -> bool {
    name.starts_with(CLOSURE)
}

/// Closures come last, in the order they had.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Function(u32),
    Closure(usize),
}

pub(super) fn merge(kept: Kept, renewed: &mut Renewed, opts: &Options) -> Result<Module, Full> {
    let new = std::mem::take(&mut renewed.module.funcs);
    if new.iter().any(|f| is_closure(&f.name)) {
        return Err("a changed function has a closure");
    }
    let Kept { mut tables, functions } = kept;
    has_same_numbers(&tables)?;
    let names: HashSet<&str> = new.iter().map(|f| f.name.as_str()).collect();
    let is_kept = |name: &str| !names.contains(name) && !renewed.is_gone(name);
    move_lines(&mut tables, renewed, &new, &is_kept)?;
    let mut stage = crate::timings::StageClock::new();
    let mut ranked = kept_functions(&functions, renewed, &is_kept)?;
    stage.mark("merge: decode kept");
    for f in new {
        let order = renewed.order_of(&f.name).ok_or("a function is new")?;
        ranked.push((Rank::Function(order), f));
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    let mut module = Module { funcs: ranked.into_iter().map(|(_, f)| f).collect() };
    add_new_data(&mut tables);
    tables::install(tables);
    stage.mark("merge: tables");
    if frontend::prunes(opts) {
        prune::before_optimizer(&mut module, |name| renewed.order_of(name).is_some())?;
    }
    stage.mark("merge: prune");
    drop_unused_data(&module);
    stage.mark("merge: unused data");
    Ok(module)
}

fn kept_functions(functions: &Functions, renewed: &Renewed, is_kept: &dyn Fn(&str) -> bool) -> Result<Vec<(Rank, Func)>, Full> {
    let files = dwarf::files();
    let mover = Mover { moves: renewed.moves(), files: &files };
    let rank = |i: usize| {
        let name = &functions.names[i];
        match is_closure(name) {
            true => Some(Rank::Closure(i)),
            false => renewed.order_of(name).map(Rank::Function),
        }
    };
    let numbers = (0..functions.names.len()).filter(|&i| is_kept(&functions.names[i]));
    let ranks: Vec<(usize, Rank)> = numbers.map(|i| Some((i, rank(i)?))).collect::<Option<_>>().ok_or(DAMAGED)?;
    let read = |&(i, rank): &(usize, Rank)| Ok((rank, mover.function(functions.read(i).ok_or(DAMAGED)?)?));
    crate::parfn::map_slice(&ranks, read).into_iter().collect()
}

/// Functions hold the number of a gc class, which counts over the whole program.
fn has_same_numbers(tables: &Tables) -> Result<(), Full> {
    let number: HashMap<&str, u64> = tables.types.iter().map(|t| (t.name.as_str(), t.tid)).collect();
    match gc::type_rows().iter().all(|t| number.get(t.name.as_str()) == Some(&t.tid)) {
        true => Ok(()),
        false => Err("the classes of the changed functions are numbered differently"),
    }
}

fn move_lines(tables: &mut Tables, renewed: &Renewed, new: &[Func], is_kept: &dyn Fn(&str) -> bool) -> Result<(), Full> {
    tables.lines.retain(|(name, _)| is_kept(name));
    for (name, (file, line)) in &mut tables.lines {
        *line = renewed.declared_now(name, *file, *line).ok_or("an unchanged function has no place of its own")?;
    }
    let now = new.iter().filter_map(|f| Some((f.name.clone(), dwarf::fn_line(&f.name)?)));
    tables.lines.extend(now);
    Ok(())
}

/// The texts and function values the changed functions use for the first time.
fn add_new_data(tables: &mut Tables) {
    let known: HashSet<String> = tables.statics.iter().map(|s| s.name.clone()).collect();
    tables.statics.extend(statics::snapshot().into_iter().filter(|s| s.text && !known.contains(&s.name)));
}

/// Nothing refers to a text or a function value that only the old body of a changed function had.
fn drop_unused_data(module: &Module) {
    let mut names: HashSet<&str> = HashSet::default();
    let mut values: HashSet<&str> = HashSet::default();
    for inst in module.funcs.iter().flat_map(|f| &f.blocks).flat_map(|b| &b.insts) {
        match &inst.op {
            Op::GlobalAddr { name } => {
                names.insert(name);
            }
            Op::FnRef { name } => {
                values.insert(name);
            }
            _ => {}
        }
    }
    let targets = statics::targets();
    fnval::retain_records(|name| values.contains(name) || targets.contains(&fnval::record_label(name)));
    statics::retain_texts(|name| names.contains(name) || targets.contains(&statics::label_of(name)));
}

/// Moves the places in an unchanged function to where they are after the edit.
struct Mover<'a> {
    moves: Moves,
    files: &'a [String],
}

impl Mover<'_> {
    fn function(&self, mut f: Func) -> Result<Func, Full> {
        self.place(&mut f.loc_stamp)?;
        for inst in f.blocks.iter_mut().flat_map(|b| &mut b.insts) {
            self.place(&mut inst.loc)?;
            for text in inst.op.messages() {
                self.message(text)?;
            }
        }
        Ok(f)
    }

    fn place(&self, loc: &mut Loc) -> Result<(), Full> {
        if !loc.is_none() && self.moves.is_edited(loc.file) {
            loc.line = self.line(loc.file, loc.line, loc.col)?;
        }
        Ok(())
    }

    fn line(&self, file: u32, line: u32, col: u32) -> Result<u32, Full> {
        self.moves.line(file, line, col).ok_or("an unchanged function shows a place that is gone")
    }

    /// The text of a failed check ends with its place.
    fn message(&self, text: &mut String) -> Result<(), Full> {
        let Some((opening, name, line, col)) = panic_table::split(text) else { return Ok(()) };
        let Some(file) = self.files.iter().position(|f| f == name) else { return Ok(()) };
        if self.moves.is_edited(file as u32) {
            let now = self.line(file as u32, line, col.into())?;
            if now != line {
                *text = format!("{opening}{name}:{now}:{col}");
            }
        }
        Ok(())
    }
}
