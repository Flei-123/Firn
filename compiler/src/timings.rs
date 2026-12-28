// SPDX-License-Identifier: MPL-2.0
use std::time::Instant;

use crate::heap;

/// **ROUND 82** — the wall clock per compiler phase (`--timings`).
///
/// The round asked where the time of the self compile goes. `perf` answers a
/// different question (which instruction), is not installed everywhere, and
/// needs permissions that a container does not always have. The question here
/// is about the PIPELINE, and one `Instant` per phase answers it exactly,
/// costs nothing and needs no tool.
///
/// The output goes to stderr, sorted by cost, so that
/// `tools/bench82/run.sh` can grep it and a regression limit can hang on it.
pub(crate) struct Timings {
    on: bool,
    start: Instant,
    last: Instant,
    rows: Vec<(&'static str, f64)>,
    heap: Vec<(&'static str, usize, usize)>,
}

impl Timings {
    pub(crate) fn new(on: bool) -> Timings {
        let now = Instant::now();
        if on {
            heap::enable();
        }
        Timings { on, start: now, last: now, rows: Vec::new(), heap: Vec::new() }
    }
    /// Closes the phase that has just run. Several passes through the same
    /// name add up — that is what makes `as`/`ld` comparable with the rest.
    pub(crate) fn mark(&mut self, what: &'static str) {
        if !self.on {
            return;
        }
        let now = Instant::now();
        let ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        self.heap.push((what, heap::live(), heap::take_peak()));
        match self.rows.iter_mut().find(|r| r.0 == what) {
            Some(r) => r.1 += ms,
            None => self.rows.push((what, ms)),
        }
    }
    pub(crate) fn print(&self) {
        if !self.on {
            return;
        }
        let total = self.start.elapsed().as_secs_f64() * 1000.0;
        let mut rows = self.rows.clone();
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        eprintln!("phase timings (milliseconds, sorted by cost)");
        for (name, ms) in &rows {
            eprintln!("  {:<18} {:9.1} ms  {:5.1} %", name, ms, ms / total * 100.0);
        }
        eprintln!("total {:.1} ms", total);
        eprintln!("heap after each phase (MB live / MB peak inside the phase)");
        for (name, live, peak) in &self.heap {
            eprintln!("  {:<18} {:8.1} {:8.1}", name, *live as f64 / 1048576.0, *peak as f64 / 1048576.0);
        }
    }
}

/// `FIRN_STAGE_TIMINGS=1`: the wall clock of the steps inside one phase, printed as they end.
pub(crate) struct StageClock {
    on: bool,
    last: Instant,
}

impl StageClock {
    pub(crate) fn new() -> StageClock {
        StageClock { on: std::env::var_os("FIRN_STAGE_TIMINGS").is_some(), last: Instant::now() }
    }

    pub(crate) fn is_on(&self) -> bool {
        self.on
    }

    pub(crate) fn mark(&mut self, name: &str) {
        if self.on {
            eprintln!("  stage {:<24} {:8.1} ms", name, self.last.elapsed().as_secs_f64() * 1000.0);
            self.last = Instant::now();
        }
    }
}
