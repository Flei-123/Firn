// SPDX-License-Identifier: MPL-2.0
//! The steps of every function that matters: it touches a watched static or starts or joins a
//! thread, itself or through a call.
//!
//! A partial check (`recheck/`) looks at its open functions only and takes the steps of all
//! others from the last full run.

use super::steps::{self, Step};
use super::trace::{self, THREAD_WORK};
use crate::ast;
use crate::fx::{HashMap, HashSet};
use crate::recheck::{self, Topic};
use crate::sema::Checker;
use crate::sema_match::MatchInfo;

pub(super) type Traces = HashMap<String, Vec<Step>>;

pub(super) fn collect(ck: &Checker, prog: &ast::Program, statics: &HashSet<&str>) -> Traces {
    let matches: Vec<MatchInfo> = (0..).map_while(crate::sema_match::match_info).collect();
    let functions = prog.funcs.iter().map(|f| f.name.as_str()).collect();
    let program = trace::Program { ck, functions, statics, matches };
    let steps_of = |f| if ast::FnDecl::passed(f) { stored(&f.name) } else { trace::trace(&program, f) };
    let all: Vec<(&str, Vec<Step>)> = prog.funcs.iter().map(|f| (f.name.as_str(), steps_of(f))).collect();
    let matter = that_matter(&all);
    let kept = all.into_iter().map(|(name, s)| (name.to_string(), steps::pruned(s, &|n| matter.contains(n))));
    kept.filter(|(_, s)| !s.is_empty()).collect()
}

/// The functions with something to follow, and everybody who calls one of them.
fn that_matter(all: &[(&str, Vec<Step>)]) -> HashSet<String> {
    let mut callers: HashMap<&str, Vec<&str>> = HashMap::default();
    for (name, s) in all {
        steps::each_call(s, &mut |callee| callers.entry(callee).or_default().push(*name));
    }
    let mut open: Vec<&str> = all.iter().filter(|(_, s)| steps::acts(s)).map(|(name, _)| *name).collect();
    let mut out: HashSet<String> = open.iter().map(|n| n.to_string()).collect();
    while let Some(name) = open.pop() {
        for caller in callers.remove(name).unwrap_or_default() {
            if out.insert(caller.to_string()) {
                open.push(caller);
            }
        }
    }
    out
}

fn stored(function: &str) -> Vec<Step> {
    steps::from_bytes(&recheck::fact(Topic::Steps, function))
}

/// Tells `recheck/` what each function does. Is anything different from the last full run?
pub(super) fn note(prog: &ast::Program, traces: &Traces) -> bool {
    let mut is_new = false;
    for f in prog.funcs.iter().filter(|f| !f.passed()) {
        let bytes = traces.get(&f.name).map(|s| steps::as_bytes(s)).unwrap_or_default();
        is_new |= bytes != recheck::fact(Topic::Steps, &f.name);
        recheck::note(Topic::Steps, &f.name, || bytes);
    }
    is_new
}

/// Adds what the known functions call and this run left out.
pub(super) fn complete(traces: &mut Traces) {
    let mut open: Vec<String> = vec!["main".to_string(), THREAD_WORK.to_string()];
    traces.values().for_each(|s| steps::each_call(s, &mut |callee| open.push(callee.to_string())));
    while let Some(name) = open.pop() {
        if traces.contains_key(&name) {
            continue;
        }
        let found = stored(&name);
        steps::each_call(&found, &mut |callee| open.push(callee.to_string()));
        traces.insert(name, found);
    }
}
