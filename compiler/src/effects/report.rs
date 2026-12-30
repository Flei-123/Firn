// SPDX-License-Identifier: MPL-2.0
//! The messages. firnc1 (`effectreport.fi`) writes the same words.

use crate::diag::{Diags, Span};
use crate::fir::{Loc, Module};

use super::set::Set;
use super::solve::{Cause, Summary};
use super::State;

struct Report<'a> {
    names: Vec<&'a str>,
    sums: &'a [Summary],
}

pub(super) fn run(module: &Module, solved: &[Summary], state: &State, dg: &mut Diags) {
    let report = Report { names: module.funcs.iter().map(|f| f.name.as_str()).collect(), sums: solved };
    for (i, name) in report.names.iter().enumerate() {
        match state.clauses.get(*name) {
            Some(c) if !c.trusted => report.declared(i, c.set, c.span, dg),
            _ => {}
        }
    }
}

impl Report<'_> {
    fn declared(&self, i: usize, declared: Set, span: Span, dg: &mut Diags) {
        let sum = &self.sums[i];
        let name = display(self.names[i]);
        let missing = sum.set.without(declared).without(Set::UNKNOWN);
        if !missing.is_empty() {
            let used: Vec<String> = missing.indices().map(|b| format!("`{}`", Set::bit(b).text())).collect();
            let chains: Vec<String> = missing.indices().map(|b| format!("`{}`: {}", Set::bit(b).text(), self.chain(i, b, dg))).collect();
            dg.report(diag(
                span,
                format!("`{name}` declares `needs {}` but also touches {}", declared.text(), used.join(", ")),
                chains.join("; "),
                format!("needs {}", declared.union(missing).text()),
            ));
        }
        self.unresolved(i, declared, span, dg);
    }

    fn unresolved(&self, i: usize, declared: Set, span: Span, dg: &mut Diags) {
        let sum = &self.sums[i];
        let chain = if sum.set.has(Set::UNKNOWN) {
            self.chain(i, Set::UNKNOWN.bits().trailing_zeros() as usize, dg)
        } else if sum.fds != 0 {
            format!("{} uses a file descriptor its caller passes in", display(self.names[i]))
        } else {
            return;
        };
        let name = display(self.names[i]);
        dg.report(diag(
            span,
            format!("`{name}` declares `needs {}`, but the compiler cannot tell what all of it reaches", declared.text()),
            chain,
            "put `assumes ...` on the function that makes the unresolved call, after checking what it can reach".to_string(),
        ));
    }

    /// `a -> b (file:line) -> system call 257 (file:line)`
    fn chain(&self, start: usize, bit: usize, dg: &Diags) -> String {
        let mut text = display(self.names[start]);
        let mut at_fn = start;
        while let Some(w) = &self.sums[at_fn].why[bit] {
            let at = place(w.at, dg);
            match &w.cause {
                Cause::Call(next) => {
                    text.push_str(&format!(" -> {}{at}", display(self.names[*next])));
                    at_fn = *next;
                    continue;
                }
                Cause::Own(what) => text.push_str(&format!(" -> {what}{at}")),
                Cause::Assumed => text.push_str(&format!(" (assumed{at})")),
                Cause::Descriptor(next, fd) => {
                    let which = fd.map_or("a descriptor of unknown origin".to_string(), |n| format!("descriptor {n}"));
                    text.push_str(&format!(" -> {}{at} with {which}", display(self.names[*next])));
                }
            }
            break;
        }
        text
    }
}

fn diag(span: Span, msg: String, note: String, help: String) -> crate::diag::Diag {
    crate::diag::Diag { msg, span, label: "here".to_string(), note: Some(note), help: Some(help) }
}

/// The source spelling of a symbol: `io__read_file` is `io.read_file`.
fn display(symbol: &str) -> String {
    let bare = symbol.trim_start_matches('_');
    let lead = &symbol[..symbol.len() - bare.len()];
    format!("{lead}{}", bare.replace("__", "."))
}

/// ` (std/fs.fi:40)`; the path below `lib/`, else the file name, so that both
/// compilers print the same however they were started.
fn place(at: Loc, dg: &Diags) -> String {
    if at.is_none() {
        return String::new();
    }
    let path = dg.file_name(at.file);
    let short = match path.rfind("lib/") {
        Some(i) if i == 0 || path.as_bytes()[i - 1] == b'/' => &path[i + 4..],
        _ => path.rsplit('/').next().unwrap_or(path),
    };
    format!(" ({short}:{})", at.line)
}
