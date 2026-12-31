mod assign;
mod calls;
mod closures;
mod handles;
mod flow;
mod invalidate;
mod path;
mod raw_storage;
mod refaddr;
mod report;
mod scope;
mod state;
mod summary;
mod types;
mod views;

use crate::callgraph::CallGraph;
use crate::diag::{Diag, Span};
use crate::sema::Checker;
use crate::ast::Program;

pub(crate) struct Finding {
    pub span: Span,
    pub msg: String,
    pub note: String,
    pub help: String,
}

pub(crate) fn hook_check(ck: &mut Checker, prog: &Program, calls: &CallGraph) {
    if !crate::borrowmode::enabled() {
        return;
    }
    let mut found: Vec<Finding> = Vec::new();
    refaddr::check(ck, prog, &mut found);
    flow::check(ck, prog, calls, &mut found);
    found.sort_by_key(|f| (f.span.file, f.span.line, f.span.col));
    found.dedup_by(|a, b| a.span.line == b.span.line && a.span.col == b.span.col && a.msg == b.msg);
    for f in found {
        ck.dg.report(Diag {
            msg: f.msg,
            span: f.span,
            label: "here".to_string(),
            note: Some(f.note),
            help: Some(f.help),
        });
    }
}
