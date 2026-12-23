// SPDX-License-Identifier: GPL-2.0-only
//! Several register moves that happen at once: arguments into their registers before a call, parameters out of them
//! in the prologue. A target may be the source of another move, so the order matters and a cycle needs `temp`.

use crate::codegen_x86::Emitter;

pub(crate) fn emit_parallel(e: &mut Emitter, moves: &[(&'static str, &'static str)], temp: &'static str) {
    for (dst, src) in sequence(moves, temp) {
        e.line(&format!("mov {}, {}", dst, src));
    }
}

fn sequence(moves: &[(&'static str, &'static str)], temp: &'static str) -> Vec<(&'static str, &'static str)> {
    let mut left: Vec<(&str, &str)> = moves.iter().copied().filter(|(d, s)| d != s).collect();
    let mut out = Vec::new();
    while !left.is_empty() {
        match left.iter().position(|(d, _)| !left.iter().any(|(_, s)| s == d)) {
            Some(k) => out.push(left.remove(k)),
            None => {
                let held = left[0].0;
                out.push((temp, held));
                left.iter_mut().filter(|(_, s)| *s == held).for_each(|m| m.1 = temp);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::sequence;

    #[test]
    fn a_target_that_is_still_read_waits() {
        assert_eq!(sequence(&[("x1", "x0"), ("x2", "x1")], "x9"), vec![("x2", "x1"), ("x1", "x0")]);
    }

    #[test]
    fn a_swap_goes_through_the_temporary() {
        assert_eq!(sequence(&[("x0", "x1"), ("x1", "x0")], "x9"), vec![("x9", "x0"), ("x0", "x1"), ("x1", "x9")]);
    }

    #[test]
    fn one_source_may_feed_two_targets() {
        assert_eq!(sequence(&[("x0", "x3"), ("x1", "x3"), ("x3", "x3")], "x9"), vec![("x0", "x3"), ("x1", "x3")]);
    }
}
