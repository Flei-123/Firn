// SPDX-License-Identifier: MPL-2.0
//! Self test of the partial check, run by `tools/check/run.sh` after a full one.
//!
//! Function after function is checked again as if it had changed. Nothing did, so
//! each run has to pass, and to find the facts of the full check again: a fact that
//! came out different would open the callers.

use super::driver::{Answer, Job};
use super::edit::Full;
use super::plan::Plan;
use super::state::State;
use crate::fx::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Tally {
    passed: usize,
    full: HashMap<Full, usize>,
    wrong: Vec<String>,
    time: Duration,
    longest: (Duration, String),
}

/// Checks every `step`-th function; the result is a report and whether all is well.
pub(super) fn run(job: &Job, state: &Rc<State>, step: usize) -> (String, bool) {
    let mut tally = Tally::default();
    for f in (0..state.functions.len()).step_by(step.max(1)) {
        one(job, state, f, &mut tally);
    }
    report(&tally)
}

fn one(job: &Job, state: &Rc<State>, function: usize, tally: &mut Tally) {
    let name = state.function_name(function);
    let start = Instant::now();
    let answer = Plan::new(state.clone(), HashMap::default()).and_then(|mut plan| {
        plan.suspect(function as u32)?;
        let expected = plan.open_count();
        Ok((job.run(&mut plan)?, expected, plan.open_count()))
    });
    let time = start.elapsed();
    match answer {
        Ok((Answer::Green, expected, open)) if expected == open => tally.passed += 1,
        Ok((Answer::Green, expected, open)) => tally.wrong.push(format!("{name}: {open} open functions instead of {expected}")),
        Ok((Answer::Red(dg), ..)) => tally.wrong.push(format!("{name}: {}", dg.render())),
        Err(why) => *tally.full.entry(why).or_default() += 1,
    }
    tally.time += time;
    if time > tally.longest.0 {
        tally.longest = (time, name.to_string());
    }
}

fn report(tally: &Tally) -> (String, bool) {
    let mut out = String::new();
    tally.wrong.iter().for_each(|w| out.push_str(&format!("WRONG {w}\n")));
    tally.full.iter().for_each(|(why, n)| out.push_str(&format!("{n} x full check: {why}\n")));
    let runs = tally.passed + tally.wrong.len() + tally.full.values().sum::<usize>();
    let mean = tally.time.as_secs_f64() * 1000.0 / runs.max(1) as f64;
    let longest = tally.longest.0.as_secs_f64() * 1000.0;
    out.push_str(&format!("recheck: {} of {runs} functions pass alone, {mean:.0} ms each, ", tally.passed));
    out.push_str(&format!("{longest:.0} ms for {}\n", tally.longest.1));
    (out, tally.wrong.is_empty())
}
