// SPDX-License-Identifier: MPL-2.0
//! **The call stack of a panic** (SPEC 13). A last pass over the finished
//! assembler text: it turns the branch of every failed check into a call (its
//! return address names the site), labels every call a panic can run through
//! and writes the table the unwinder in `panic_stack/README.md` reads. The hot path does
//! not change by one octet.

mod sites;
mod table;

use crate::fir::Func;
use crate::fx::{HashMap, HashSet};
use crate::target::Arch;
use sites::{Kind, Symbols};
use std::fmt::Write as _;

pub(crate) use sites::Function;

/// The library's hook (`lib/std/rt.fi`): empty when no stack is printed.
const TRACE_FN: &str = "rt__panic_trace";
const ANCHOR: &str = ".Lstk_anchor";

/// The assembler text of one function.
pub(crate) struct Code<'a> {
    pub(crate) func: &'a Func,
    pub(crate) text: String,
    /// What `read` found in it.
    pub(crate) stack: Function,
}

/// A hosted program with checks prints a stack; a kernel, a `#[panic_handler]`
/// and release-fast do not.
pub(crate) fn wanted() -> bool {
    crate::panic_table::layout() == crate::panic_table::Layout::Parts && crate::checkmode::is_checked()
}

pub(crate) struct Stack {
    strings: Vec<String>,
    table: String,
}

impl Stack {
    /// Pool strings that follow `panic_rt::words(true)`.
    pub(crate) fn strings(&self) -> &[String] {
        &self.strings
    }

    /// The table itself; goes behind the trampoline.
    pub(crate) fn table_asm(&self) -> &str {
        &self.table
    }
}

/// Finds the sites in the text of `f`; nothing when no stack is printed.
pub(crate) fn read(text: &str, f: &Func, arch: Arch) -> Function {
    if !wanted() {
        return Function::default();
    }
    let syms = Symbols {
        trace: crate::codegen_x86::label(TRACE_FN),
        thread_entry: crate::codegen_x86::label(crate::thread::ENTRY),
    };
    sites::scan(text, &crate::codegen_x86::label(&f.name), arch, &syms)
}

/// Takes the functions back out of `out`: the text of `funcs[i]` ends at `ends[i]`.
pub(crate) fn split<'a>(out: &mut String, start: usize, ends: &[usize], funcs: Vec<&'a Func>, arch: Arch) -> Vec<Code<'a>> {
    let all = out.split_off(start);
    let mut from = 0;
    let cut = |(func, end): (&'a Func, &usize)| {
        let text = all[from..end - start].to_string();
        from = end - start;
        Code { func, stack: read(&text, func, arch), text }
    };
    funcs.into_iter().zip(ends).map(cut).collect()
}

/// Writes the functions (all of the object, in one section) to `out` and
/// returns the table, or `None` when this program has no panic to trace.
pub(crate) fn write(out: &mut String, code: &[Code], arch: Arch) -> Option<Stack> {
    // Tens of megabytes for a kernel: growing step by step copies them again and again.
    let text_len: usize = code.iter().map(|c| c.text.len()).sum();
    out.reserve(text_len + text_len / 8);
    let stack = if wanted() { trace(out, code, arch) } else { None };
    if stack.is_none() {
        // COFF gets no line table: the positions were only meant for the stack table.
        let positions = !crate::target::windows();
        code.iter().for_each(|c| copy(out, &c.text, positions));
    }
    stack
}

fn copy(out: &mut String, text: &str, positions: bool) {
    if positions {
        return out.push_str(text);
    }
    text.split_inclusive('\n').filter(|l| !l.trim_ascii_start().starts_with(".loc ")).for_each(|l| out.push_str(l));
}

fn trace(out: &mut String, code: &[Code], arch: Arch) -> Option<Stack> {
    let may_panic = may_panic(code)?;
    let positions = !crate::target::windows();
    let files = crate::dwarf::files();
    let mut table = table::Table::new(ANCHOR, &files, crate::panic_rt::words(true).len());
    let mut labels = 0;
    for (index, c) in code.iter().enumerate() {
        let (text, stack) = (&c.text, &c.stack);
        let mut done = 0;
        if index == 0 {
            copy(out, &text[..stack.start], positions);
            let _ = writeln!(out, "{}:", ANCHOR);
            done = stack.start;
        }
        let owner = table::Owner { name: &c.func.name, frame: stack.frame, inlined: &c.func.inlined };
        let recorded = stack.sites.iter().filter(|s| is_recorded(&s.kind, &may_panic));
        for (k, site) in recorded.enumerate() {
            let label = format!(".Lstk{}", labels);
            labels += 1;
            table.add(&label, site.pos, &owner, k == 0);
            copy(out, &text[done..site.from], positions);
            write_site(out, &text[site.from..site.to], &site.kind, stack.frame, arch);
            let _ = write!(out, "\n{}:", label);
            done = site.to;
        }
        copy(out, &text[done..], positions);
    }
    let asm = table.asm();
    Some(Stack { strings: table.strings.list, table: asm })
}

/// The line of a recorded site; the branch of a failed check becomes a call.
fn write_site(out: &mut String, line: &str, kind: &Kind, frame: u32, arch: Arch) {
    let a64 = arch == Arch::Aarch64;
    match kind {
        Kind::Panic if a64 => {
            // `bl` overwrites x30, the only return address of a frameless leaf.
            if frame != 0 {
                out.push_str("    mov x1, x30\n");
            }
            out.push_str(&line.replacen("b ", "bl ", 1));
        }
        Kind::Panic => out.push_str(&line.replacen("jmp ", "call ", 1)),
        Kind::Trace if a64 => out.push_str("    bl .Lpanic_a64_trace"),
        Kind::Trace => out.push_str("    call .Lpanic_trace"),
        Kind::Direct(_) | Kind::Indirect => out.push_str(line),
    }
}

/// The labels of the functions on a way to a panic; `None` when there is no
/// panic at all.
fn may_panic(code: &[Code]) -> Option<HashSet<String>> {
    if !code.iter().any(|c| c.stack.sites.iter().any(|s| matches!(s.kind, Kind::Panic | Kind::Trace))) {
        return None;
    }
    let mut callers: HashMap<&str, Vec<usize>> = HashMap::default();
    let mut found: Vec<usize> = Vec::new();
    for (i, c) in code.iter().enumerate() {
        for site in &c.stack.sites {
            if let Kind::Direct(target) = &site.kind {
                callers.entry(target).or_default().push(i);
            }
        }
        if c.stack.sites.iter().any(|s| !matches!(s.kind, Kind::Direct(_))) {
            found.push(i);
        }
    }
    let mut set: HashSet<String> = HashSet::default();
    while let Some(i) = found.pop() {
        let label = crate::codegen_x86::label(&code[i].func.name);
        if let Some(more) = callers.get(label.as_str()) {
            if !set.contains(&label) {
                found.extend(more);
            }
        }
        set.insert(label);
    }
    Some(set)
}

fn is_recorded(kind: &Kind, may_panic: &HashSet<String>) -> bool {
    match kind {
        Kind::Direct(t) => may_panic.contains(t.as_str()),
        _ => true,
    }
}
