// SPDX-License-Identifier: MPL-2.0
//! Folds the `.text` pieces of one function into position independent runs.
//!
//! A jump inside its own function has the same length wherever the function
//! ends up, as long as nothing in between pads to an absolute boundary. Such
//! jumps are settled here; labels, relocations and source positions stay as
//! offsets into the run, so the whole-text pass has almost nothing left to do.

use super::{br_len, encode_rel, Asm, BrKind, PendReloc, Piece, SEC_TEXT};
use crate::fx::{HashMap, HashSet};

/// Encoded bytes of consecutive pieces; all offsets are relative to `bytes`.
#[derive(Clone, Debug, Default)]
pub(super) struct Run {
    pub bytes: Vec<u8>,
    pub relocs: Vec<PendReloc>,
    pub labels: Vec<(String, usize)>,
    pub locs: Vec<Loc>,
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
    a.pieces[SEC_TEXT] = merge(pieces, &long, &globals)?;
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
    for p in pieces {
        if let Piece::Branch { kind, target, .. } = p {
            // A jump that leaves the function has a length only the whole
            // text decides, and it would move everything behind it.
            if *kind != BrKind::Call && !labels.contains_key(target.name.as_str()) {
                return None;
            }
        }
    }
    let mut long = vec![false; pieces.len()];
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

fn merge(pieces: Vec<Piece>, long: &[bool], globals: &HashSet<&str>) -> Result<Vec<Piece>, String> {
    let ends = offsets_of_labels(&pieces, long);
    let mut out = Vec::new();
    let mut run = Run::default();
    // Offset of the current run within the function.
    let mut base = 0u64;
    for (i, p) in pieces.into_iter().enumerate() {
        let at = run.bytes.len();
        match p {
            Piece::Fixed { bytes, relocs } => {
                run.bytes.extend_from_slice(&bytes);
                run.relocs.extend(relocs.into_iter().map(|r| PendReloc { at: r.at + at, ..r }));
            }
            Piece::Label { name } => run.labels.push((name, at)),
            Piece::Loc { file, line, col } => run.locs.push(Loc { at, file, line, col }),
            Piece::Align { .. } => {}
            Piece::Branch { kind, target, .. } => {
                let open = kind == BrKind::Call && globals.contains(target.name.as_str());
                match ends.get(&target.name).filter(|_| !open) {
                    Some(&to) => {
                        let end = base + at as u64 + br_len(kind, long[i]) as u64;
                        encode_rel(kind, long[i], to as i64 - end as i64, &mut run.bytes)?;
                    }
                    None => {
                        base += at as u64 + br_len(kind, true) as u64;
                        flush(&mut out, &mut run);
                        out.push(Piece::Branch { kind, target, long: true });
                    }
                }
            }
            other => {
                flush(&mut out, &mut run);
                out.push(other);
            }
        }
    }
    flush(&mut out, &mut run);
    Ok(out)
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

fn flush(out: &mut Vec<Piece>, run: &mut Run) {
    let empty = run.bytes.is_empty() && run.labels.is_empty() && run.locs.is_empty();
    if !empty {
        out.push(Piece::Run(Box::new(std::mem::take(run))));
    }
}
