// SPDX-License-Identifier: MPL-2.0
//! Functions that call each other in a circle.
//!
//! An edit can close such a circle through functions that are not open. Their facts
//! were found without it, so all of them have to be looked at together.

use super::session::Found;
use super::state::State;
use crate::callgraph::groups_of;
use crate::fx::{HashMap, HashSet};

/// The functions of the state that stand in a circle with an open one and are not open.
pub(super) fn to_open(state: &State, found: &Found, open: &HashSet<u32>) -> Vec<u32> {
    let known = state.functions.len();
    let mut added: HashMap<&str, usize> = HashMap::default();
    let numbers: Vec<usize> = found.functions.iter().map(|f| {
        let next = known + added.len();
        state.function(&f.name).unwrap_or_else(|| *added.entry(&f.name).or_insert(next))
    }).collect();
    let mut edges: Vec<Vec<usize>> = Vec::with_capacity(known + added.len());
    edges.extend(state.functions.iter().map(|f| f.callees.iter().map(|&c| c as usize).collect()));
    edges.resize(known + added.len(), Vec::new());
    let mut is_different = false;
    for (f, &number) in found.functions.iter().zip(&numbers).filter(|(f, _)| f.open) {
        let mut callees: Vec<usize> = f.callees.iter().map(|&c| numbers[c as usize]).collect();
        callees.sort_unstable();
        is_different |= callees != edges[number];
        edges[number] = callees;
    }
    if !is_different {
        return Vec::new();
    }
    let is_open = |f: usize| f >= known || open.contains(&(f as u32));
    let circles = groups_of(&edges).into_iter().filter(|g| g.len() > 1 && g.iter().any(|&f| is_open(f)));
    circles.flatten().filter(|&f| !is_open(f)).map(|f| f as u32).collect()
}
