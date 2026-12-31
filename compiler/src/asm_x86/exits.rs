// SPDX-License-Identifier: MPL-2.0
//! Folded functions whose jumps out may still be short ones.
//!
//! `fold.rs` gives a jump that leaves its function the long form. `as` would
//! take the short form if the target ended up within reach, which happens to
//! the functions right beside a shared panic trampoline. Those are found here
//! and go through the whole-text pass piece by piece.

use super::{br_len, Asm, BrKind, Piece, SEC_TEXT};
use crate::fx::{HashMap, HashSet};

/// The long form of a jump is at most three times as long as the short one, so
/// a stretch longer than this is out of reach of a short jump in any layout.
const REACH: u64 = 3 * (128 + 6);

fn longest(p: &Piece) -> u64 {
    match p {
        Piece::Fixed { bytes, .. } => bytes.len() as u64,
        Piece::Run(run) => run.bytes.len() as u64,
        Piece::Branch { kind, .. } => br_len(*kind, true) as u64,
        _ => 0,
    }
}

/// Offset, kind and target of every jump out of the folded runs of `part`.
fn jumps_out(part: &Asm, start: u64) -> Vec<(u64, &str)> {
    let mut found = Vec::new();
    let mut at = start;
    for p in &part.pieces[SEC_TEXT] {
        if let Piece::Run(run) = p {
            let jumps = run.exits.iter().filter(|e| e.kind != BrKind::Call);
            found.extend(jumps.map(|e| (at + e.at as u64, e.target.name.as_str())));
        }
        at += longest(p);
    }
    found
}

/// The text length of every part in the longest form, and where it then starts.
fn starts(parts: &[Asm]) -> Vec<u64> {
    let lengths = crate::parfn::map_slice(parts, |part| part.pieces[SEC_TEXT].iter().map(longest).sum::<u64>());
    let mut end = 0;
    let start = |length| {
        let at = end;
        end += length;
        at
    };
    lengths.into_iter().map(start).collect()
}

/// Offset of every label of `part` that some jump asks for.
fn places_in<'a>(part: &'a Asm, start: u64, wanted: &HashSet<&str>) -> Vec<(&'a str, u64)> {
    let mut found = Vec::new();
    let mut at = start;
    for p in &part.pieces[SEC_TEXT] {
        match p {
            Piece::Label { name } if wanted.contains(name.as_str()) => found.push((name.as_str(), at)),
            Piece::Run(run) => {
                let labels = run.labels.iter().filter(|l| wanted.contains(l.0.as_str()));
                found.extend(labels.map(|(name, off)| (name.as_str(), at + *off as u64)));
            }
            _ => {}
        }
        at += longest(p);
    }
    found
}

/// The parts that must not stay folded. Every build looks at every function
/// here, so the walks over the parts run on several threads.
pub(super) fn within_reach(parts: &[Asm]) -> Vec<usize> {
    let placed: Vec<(&Asm, u64)> = parts.iter().zip(starts(parts)).collect();
    let jumps: Vec<Vec<(u64, &str)>> = crate::parfn::map_slice(&placed, |&(part, start)| jumps_out(part, start));
    let wanted: HashSet<&str> = jumps.iter().flatten().map(|j| j.1).collect();
    let labels = crate::parfn::map_slice(&placed, |&(part, start)| places_in(part, start, &wanted));
    let places: HashMap<&str, u64> = labels.into_iter().flatten().collect();
    let near = |&(from, target): &(u64, &str)| places.get(target).is_some_and(|to| to.abs_diff(from) <= REACH);
    (0..parts.len()).filter(|&k| jumps[k].iter().any(near)).collect()
}

#[cfg(test)]
mod tests {
    use crate::asm_x86::{frag, par, Asm, SEC_TEXT};

    fn functions(count: usize) -> String {
        let one = |k: usize| {
            let body = "    add rax, 1\n    jne .Lf{k}_1\n    jmp .Ltrap\n.Lf{k}_1:\n    ret\n".repeat(1);
            format!(".globl f{k}\nf{k}:\n{}", body.replace("{k}", &k.to_string()))
        };
        let all: String = (0..count).map(one).collect();
        format!("{}.globl trap\ntrap:\n.Ltrap:\n    ud2\n", all)
    }

    #[test]
    fn a_jump_beside_its_target_is_short_and_a_far_one_long() {
        let text = functions(200);
        let mut serial = Asm::new();
        serial.feed(&text).unwrap();
        let serial = serial.finish().unwrap();
        let parallel = par::parallel(&text, 4).expect("parses").finish().unwrap();
        assert_eq!(parallel.sections[SEC_TEXT].bytes, serial.sections[SEC_TEXT].bytes);
        // both forms occur: 9 bytes with a short jump, 12 with a long one
        let len = serial.sections[SEC_TEXT].bytes.len();
        assert!(len > 200 * 9 + 2 && len < 200 * 12 + 2, "{len}");
    }

    #[test]
    fn a_jump_out_is_part_of_the_run() {
        let a = frag::function(".globl f\nf:\n    jmp .Ltrap\n    call g\n    ret\n", None).unwrap();
        assert_eq!(a.pieces[SEC_TEXT].len(), 1);
    }
}
