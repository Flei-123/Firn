// SPDX-License-Identifier: MPL-2.0
//! Folds the `.text` pieces of one function into position independent runs.
//!
//! A jump inside its own function has the same length wherever the function
//! ends up, as long as nothing in between pads to an absolute boundary. Such
//! jumps are settled here; labels, relocations and source positions stay as
//! offsets into the run, so the whole-text pass has almost nothing left to do.
//!
//! A jump that leaves the function takes the long form. That is what `as`
//! writes too, unless the target is close by: `exits.rs` finds the functions
//! where it may be, and those stay unfolded.

use super::{br_len, encode_rel, Asm, BrKind, PendReloc, Piece, Target, SEC_TEXT};
use crate::fx::{HashMap, HashSet};

/// Encoded bytes of consecutive pieces; all offsets are relative to `bytes`.
#[derive(Clone, Debug, Default)]
pub(super) struct Run {
    pub bytes: Vec<u8>,
    pub relocs: Vec<PendReloc>,
    pub exits: Vec<Exit>,
    pub labels: Vec<(String, usize)>,
    pub locs: Vec<Loc>,
}

/// A jump or call out of the run, in its long form with an empty distance.
#[derive(Clone, Debug)]
pub(super) struct Exit {
    pub at: usize,
    pub kind: BrKind,
    pub target: Target,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Loc {
    pub at: usize,
    pub file: u32,
    pub line: u32,
    pub col: u32,
}

/// Leaves the pieces as they are when a length depends on the final position.
pub(super) fn fold(a: &mut Asm) -> Result<(), String> {
    let globals: HashSet<&str> = a.globals.iter().map(String::as_str).collect();
    let Some(long) = relax(&a.pieces[SEC_TEXT]) else { return Ok(()) };
    let pieces = std::mem::take(&mut a.pieces[SEC_TEXT]);
    let (merged, jumped) = merge(pieces, &long, &globals)?;
    a.pieces[SEC_TEXT] = merged;
    drop_settled_labels(a, &jumped);
    Ok(())
}

/// Which branches need the long form; `None` if folding is not safe.
fn relax(pieces: &[Piece]) -> Option<Vec<bool>> {
    let mut labels: HashMap<&str, usize> = HashMap::default();
    for (i, p) in pieces.iter().enumerate() {
        match p {
            Piece::Label { name } => {
                labels.insert(name, i);
            }
            Piece::Align { n } if *n > 1 => return None,
            Piece::Uleb { .. } | Piece::Run(_) => return None,
            _ => {}
        }
    }
    let leaves = |p: &Piece| match p {
        Piece::Branch { target, .. } => !labels.contains_key(target.name.as_str()),
        _ => false,
    };
    let mut long: Vec<bool> = pieces.iter().map(leaves).collect();
    let mut offsets = vec![0u64; pieces.len()];
    loop {
        let mut off = 0;
        for (i, p) in pieces.iter().enumerate() {
            offsets[i] = off;
            off += match p {
                Piece::Fixed { bytes, .. } => bytes.len() as u64,
                Piece::Branch { kind, .. } => br_len(*kind, long[i]) as u64,
                _ => 0,
            };
        }
        let mut changed = false;
        for (i, p) in pieces.iter().enumerate() {
            let Piece::Branch { kind, target, .. } = p else { continue };
            if long[i] || *kind == BrKind::Call {
                continue;
            }
            let Some(&to) = labels.get(target.name.as_str()) else { continue };
            let disp = offsets[to] as i64 - (offsets[i] + br_len(*kind, false) as u64) as i64;
            if !(-128..=127).contains(&disp) {
                long[i] = true;
                changed = true;
            }
        }
        if !changed {
            return Some(long);
        }
    }
}

fn merge(pieces: Vec<Piece>, long: &[bool], globals: &HashSet<&str>) -> Result<(Vec<Piece>, HashSet<String>), String> {
    let ends = offsets_of_labels(&pieces, long);
    let mut run = Run::default();
    let mut jumped = HashSet::default();
    for (i, p) in pieces.into_iter().enumerate() {
        let at = run.bytes.len();
        match p {
            Piece::Fixed { bytes, relocs } => {
                run.bytes.extend_from_slice(&bytes);
                run.relocs.extend(relocs.into_iter().map(|r| PendReloc { at: r.at + at, ..r }));
            }
            Piece::Label { name } => run.labels.push((name, at)),
            Piece::Loc { file, line, col } => run.locs.push(Loc { at, file, line, col }),
            Piece::Branch { kind, target, .. } => {
                let open = kind == BrKind::Call && globals.contains(target.name.as_str());
                let inside = ends.get(&target.name).filter(|_| !open);
                let end = at + br_len(kind, long[i]);
                encode_rel(kind, long[i], inside.map_or(0, |&to| to as i64 - end as i64), &mut run.bytes)?;
                if inside.is_none() {
                    run.exits.push(Exit { at, kind, target });
                } else {
                    jumped.insert(target.name);
                }
            }
            Piece::Align { .. } => {}
            Piece::Uleb { .. } | Piece::Run(_) => unreachable!("`relax` refuses these"),
        }
    }
    let empty = run.bytes.is_empty() && run.labels.is_empty() && run.locs.is_empty();
    let merged = if empty { Vec::new() } else { vec![Piece::Run(Box::new(run))] };
    Ok((merged, jumped))
}

fn offsets_of_labels(pieces: &[Piece], long: &[bool]) -> HashMap<String, u64> {
    let mut at = HashMap::default();
    let mut off = 0u64;
    for (i, p) in pieces.iter().enumerate() {
        match p {
            Piece::Fixed { bytes, .. } => off += bytes.len() as u64,
            Piece::Branch { kind, .. } => off += br_len(*kind, long[i]) as u64,
            Piece::Label { name } => {
                at.insert(name.clone(), off);
            }
            _ => {}
        }
    }
    at
}

/// Most local labels were targets of jumps that are settled now. The numbered
/// ones stay, the tables behind the functions refer to them. Other labels may
/// be asked for from another function (the panic stack anchor), so they stay.
fn drop_settled_labels(a: &mut Asm, jumped: &HashSet<String>) {
    let mut wanted: HashSet<String> = HashSet::default();
    for p in a.pieces.iter().flatten() {
        match p {
            Piece::Fixed { relocs, .. } => wanted.extend(relocs.iter().map(|r| r.name.clone())),
            Piece::Branch { target, .. } => {
                wanted.insert(target.name.clone());
            }
            Piece::Run(run) => {
                wanted.extend(run.relocs.iter().map(|r| r.name.clone()));
                wanted.extend(run.exits.iter().map(|e| e.target.name.clone()));
            }
            _ => {}
        }
    }
    for p in &mut a.pieces[SEC_TEXT] {
        if let Piece::Run(run) = p {
            run.labels.retain(|(name, _)| {
                !jumped.contains(name) || name.contains(super::frag::PLACEHOLDER) || wanted.contains(name)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::asm_x86::{frag, Piece, SEC_TEXT};

    #[test]
    fn a_label_nobody_jumps_to_survives_folding() {
        let text = ".globl f\nf:\n.Lstk_anchor:\n    jne .Lhere\n.Lhere:\n    ret\n";
        let a = frag::function(text, None).unwrap();
        let Piece::Run(run) = &a.pieces[SEC_TEXT][0] else { panic!("not folded") };
        let names: Vec<&str> = run.labels.iter().map(|l| l.0.as_str()).collect();
        assert!(names.contains(&".Lstk_anchor") && !names.contains(&".Lhere"), "{names:?}");
    }
}
