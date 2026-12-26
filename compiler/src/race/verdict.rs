// SPDX-License-Identifier: MPL-2.0
//! Which of the recorded accesses are a race.
//!
//! A static is reported when an unlocked write can happen at the same time as another
//! unlocked access: two thread instances (one of them writes), a writing thread beside
//! `main` while threads run, or `main` writing while threads run that reach it.

use super::walk::{Access, Found, MAIN};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};

pub(super) struct Race {
    pub(super) name: String,
    /// the write to point at
    pub(super) span: Span,
}

pub(super) fn races(found: &Found) -> Vec<Race> {
    let mut by_name: HashMap<&str, Vec<&Access>> = HashMap::default();
    for a in &found.accesses {
        by_name.entry(a.name.as_str()).or_default().push(a);
    }
    let mut out: Vec<Race> = by_name
        .into_iter()
        .filter_map(|(name, list)| Some(Race { name: name.to_string(), span: racing_write(found, &list)? }))
        .collect();
    out.sort_by_key(|r| (r.span.file, r.span.line, r.span.col));
    out
}

fn racing_write(found: &Found, list: &[&Access]) -> Option<Span> {
    let in_threads: HashSet<usize> = list.iter().filter(|a| a.thread != MAIN).map(|a| a.thread).collect();
    let instances: u32 = in_threads.iter().map(|t| found.instances(*t)).sum();
    let main_beside = list.iter().any(|a| a.thread == MAIN && a.concurrent);
    let thread_write = list.iter().find(|a| a.thread != MAIN && a.write);
    if let Some(w) = thread_write {
        if instances >= 2 || main_beside {
            return Some(w.span);
        }
    }
    let main_write = list.iter().find(|a| a.thread == MAIN && a.write && a.concurrent)?;
    (!in_threads.is_empty()).then_some(main_write.span)
}
