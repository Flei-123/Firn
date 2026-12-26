// SPDX-License-Identifier: MPL-2.0
//! **The call stack of a panic** (SPEC 13). A last pass over the finished
//! assembler text: it turns the branch of every failed check into a call (its
//! return address names the site), labels every call a panic can run through
//! and writes the table the unwinder in `panic_stack/README.md` reads. The hot path does
//! not change by one octet.

mod ranges;
mod sites;
mod table;

use crate::fir::{Func, InlinedAt};
use crate::fx::{HashMap, HashSet};
use crate::target::Arch;
use sites::{Function, Kind, Symbols};

/// The library's hook (`lib/std/rt.fi`): empty when no stack is printed.
const TRACE_FN: &str = "rt__panic_trace";
const ANCHOR: &str = ".Lstk_anchor";

/// What the code generator knows about the functions in the text, by label.
#[derive(Default)]
pub(crate) struct Bodies(HashMap<String, (String, Vec<InlinedAt>)>);

impl Bodies {
    pub(crate) fn add(&mut self, f: &Func) {
        self.0.insert(crate::codegen_x86::label(&f.name), (f.name.clone(), f.inlined.clone()));
    }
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

/// Rewrites `text` (all functions of the object, in one section) and returns
/// the table, or `None` when this program has no panic to trace.
pub(crate) fn apply(text: &mut String, bodies: &Bodies, arch: Arch) -> Option<Stack> {
    let (rewritten, stack) = match if wanted() { trace(text, bodies, arch) } else { None } {
        Some((rewritten, stack)) => (Some(rewritten), Some(stack)),
        None => (None, None),
    };
    if let Some(rewritten) = rewritten {
        *text = rewritten;
    }
    // COFF gets no line table: the positions were only meant for the table.
    if crate::target::windows() {
        *text = without_positions(text);
    }
    stack
}

fn without_positions(text: &str) -> String {
    text.lines().filter(|l| !l.trim_start().starts_with(".loc ")).flat_map(|l| [l, "\n"]).collect()
}

fn trace(text: &str, bodies: &Bodies, arch: Arch) -> Option<(String, Stack)> {
    let lines: Vec<&str> = text.lines().collect();
    let syms = Symbols {
        trace: crate::codegen_x86::label(TRACE_FN),
        thread_entry: crate::codegen_x86::label(crate::thread::ENTRY),
    };
    let starts_function = |line: &str| line.trim().strip_suffix(':').is_some_and(|l| bodies.0.contains_key(l));
    let ranges = ranges::split(&lines, starts_function);
    let functions: Vec<Function> = ranges::map(&ranges, |r| {
        sites::scan(&lines, r, arch, &syms, &|l| bodies.0.contains_key(l))
    })
    .into_iter()
    .flatten()
    .collect();
    let may_panic = may_panic(&functions)?;
    let files = crate::dwarf::files();
    let mut table = table::Table::new(ANCHOR, &files, crate::panic_rt::words(true).len());
    let mut edits: HashMap<usize, (Edit, String)> = HashMap::default();
    for f in &functions {
        let (name, inlined) = &bodies.0[&f.label];
        let owner = table::Owner { name, frame: f.frame, inlined };
        let recorded = f.sites.iter().filter(|s| is_recorded(&s.kind, &may_panic));
        for (k, site) in recorded.enumerate() {
            let label = format!(".Lstk{}", edits.len());
            table.add(&label, site.pos, &owner, k == 0);
            edits.insert(site.line, (Edit::of(&site.kind, f.frame), label));
        }
    }
    let first = functions.first().map(|f| format!("{}:", f.label))?;
    let anchor = lines.iter().position(|l| l.trim() == first);
    let rewritten =
        ranges::map(&ranges, |r| rewrite(&lines, r, &edits, anchor, arch)).concat();
    let asm = table.asm();
    Some((rewritten, Stack { strings: table.strings.list, table: asm }))
}

/// The functions on a way to a panic; `None` when there is no panic at all.
fn may_panic(functions: &[Function]) -> Option<HashSet<&str>> {
    let has = |f: &Function, k: fn(&Kind) -> bool| f.sites.iter().any(|s| k(&s.kind));
    if !functions.iter().any(|f| has(f, |k| matches!(k, Kind::Panic | Kind::Trace))) {
        return None;
    }
    let mut set: HashSet<&str> = functions
        .iter()
        .filter(|f| has(f, |k| !matches!(k, Kind::Direct(_))))
        .map(|f| f.label.as_str())
        .collect();
    loop {
        let before = set.len();
        for f in functions {
            if f.sites.iter().any(|s| matches!(&s.kind, Kind::Direct(t) if set.contains(t.as_str()))) {
                set.insert(&f.label);
            }
        }
        if set.len() == before {
            return Some(set);
        }
    }
}

fn is_recorded(kind: &Kind, may_panic: &HashSet<&str>) -> bool {
    match kind {
        Kind::Direct(t) => may_panic.contains(t.as_str()),
        _ => true,
    }
}

/// How the line of a recorded site changes.
enum Edit {
    Keep,
    Panic { frameless: bool },
    Trace,
}

impl Edit {
    fn of(kind: &Kind, frame: u32) -> Edit {
        match kind {
            Kind::Panic => Edit::Panic { frameless: frame != 0 },
            Kind::Trace => Edit::Trace,
            _ => Edit::Keep,
        }
    }
}

fn rewrite(
    lines: &[&str],
    range: std::ops::Range<usize>,
    edits: &HashMap<usize, (Edit, String)>,
    anchor: Option<usize>,
    arch: Arch,
) -> String {
    let a64 = arch == Arch::Aarch64;
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate().take(range.end).skip(range.start) {
        if anchor == Some(i) {
            out.push_str(ANCHOR);
            out.push_str(":\n");
        }
        let Some((kind, label)) = edits.get(&i) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        match kind {
            Edit::Keep => out.push_str(line),
            Edit::Panic { frameless } if a64 => {
                // `bl` overwrites x30, the only return address of a frameless leaf.
                if *frameless {
                    out.push_str("    mov x1, x30\n");
                }
                out.push_str(&line.replacen("b ", "bl ", 1));
            }
            Edit::Panic { .. } => out.push_str(&line.replacen("jmp ", "call ", 1)),
            Edit::Trace if a64 => out.push_str("    bl .Lpanic_a64_trace"),
            Edit::Trace => out.push_str("    call .Lpanic_trace"),
        }
        out.push('\n');
        out.push_str(label);
        out.push_str(":\n");
    }
    out
}
