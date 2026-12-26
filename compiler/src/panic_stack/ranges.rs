// SPDX-License-Identifier: MPL-2.0
//! The text in ranges of whole functions, so that the passes over it run on
//! several threads.

use std::ops::Range;

/// Smaller texts are done before threads have started.
const MIN_LINES: usize = 50_000;
/// More ranges than threads, so that one large function does not stall the rest.
const RANGES_PER_THREAD: usize = 4;

/// Consecutive ranges covering `lines`; each but the first starts at a line
/// `is_function_start` accepts.
pub(super) fn split(lines: &[&str], is_function_start: impl Fn(&str) -> bool) -> Vec<Range<usize>> {
    let threads = crate::parfn::threads_from("FIRN_CODEGEN_THREADS");
    if threads <= 1 || lines.len() < MIN_LINES {
        return vec![0..lines.len()];
    }
    let size = lines.len() / (threads * RANGES_PER_THREAD) + 1;
    let mut out = Vec::new();
    let mut from = 0;
    while from < lines.len() {
        let mut to = (from + size).min(lines.len());
        while to < lines.len() && !is_function_start(lines[to]) {
            to += 1;
        }
        out.push(from..to);
        from = to;
    }
    out
}

/// `work` on every range, results in the order of the ranges.
pub(super) fn map<R: Send>(ranges: &[Range<usize>], work: impl Fn(Range<usize>) -> R + Sync) -> Vec<R> {
    if ranges.len() <= 1 {
        return ranges.iter().cloned().map(work).collect();
    }
    let weights = ranges.iter().map(Range::len).collect();
    let done = crate::parcodegen::map_owned(ranges.to_vec(), weights, work);
    done.into_iter().map(|(r, _)| r).collect()
}
