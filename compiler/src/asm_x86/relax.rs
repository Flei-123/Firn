// SPDX-License-Identifier: MPL-2.0
//! Where every piece ends up: how long each jump and each distance is, and
//! from that the place of every label.
//!
//! `as` starts with the short forms and only lets them grow. That makes the
//! fixed point unique, and it is reached in a few rounds. The names are looked
//! up once, a round then works on numbers.

use super::{br_len, BrKind, Piece, N_SEC};
use crate::asm_uleb::{self, Uleb};
use crate::fx::{HashMap, HashSet};

/// Lengths only grow, so this is far more than any text needs.
const MAX_ROUNDS: usize = 64;

type Pieces = [Vec<Piece>; N_SEC];

/// Label name -> (section, offset); the names are borrowed from the pieces.
#[derive(Default)]
pub(super) struct Labels<'a> {
    ids: HashMap<&'a str, usize>,
    places: Vec<(usize, u64)>,
}

impl Labels<'_> {
    pub(super) fn get(&self, name: &str) -> Option<(usize, u64)> {
        self.ids.get(name).map(|&id| self.places[id])
    }
}

/// Where a label is defined: `at` bytes into a piece.
struct Definition {
    section: usize,
    piece: usize,
    at: u64,
    label: usize,
}

/// A piece whose length depends on where labels are.
struct Elastic {
    section: usize,
    piece: usize,
    need: Need,
}

enum Need {
    /// `None`: the target lies elsewhere, the jump is always long.
    Jump(BrKind, Option<usize>),
    Distance { to: usize, from: usize },
}

pub(super) struct Layout<'a> {
    pub(super) labels: Labels<'a>,
    /// Length of every piece; what an `Align` adds is not in here.
    pub(super) sizes: [Vec<u64>; N_SEC],
}

pub(super) fn relax<'a>(pieces: &'a Pieces, is_global: &HashSet<&str>) -> Result<Layout<'a>, String> {
    let (mut labels, definitions) = define(pieces);
    let elastic = find_elastic(pieces, &labels, is_global)?;
    let mut sizes = std::array::from_fn(|sec| pieces[sec].iter().map(first_size).collect::<Vec<u64>>());
    for _ in 0..MAX_ROUNDS {
        let offsets = std::array::from_fn(|sec| offsets(&pieces[sec], &sizes[sec]));
        for d in &definitions {
            labels.places[d.label] = (d.section, offsets[d.section][d.piece] + d.at);
        }
        if !grow(&elastic, &labels, &offsets, &mut sizes)? {
            break;
        }
    }
    Ok(Layout { labels, sizes })
}

fn define(pieces: &Pieces) -> (Labels<'_>, Vec<Definition>) {
    let mut labels = Labels::default();
    let mut definitions = Vec::new();
    for (section, list) in pieces.iter().enumerate() {
        for (piece, p) in list.iter().enumerate() {
            let mut add = |name, at| {
                let next = labels.places.len();
                let label = *labels.ids.entry(name).or_insert(next);
                if label == next {
                    labels.places.push((section, 0));
                }
                // the last definition of a name counts
                labels.places[label].0 = section;
                definitions.push(Definition { section, piece, at, label });
            };
            match p {
                Piece::Label { name } => add(name.as_str(), 0),
                Piece::Run(run) => run.labels.iter().for_each(|(name, at)| add(name.as_str(), *at as u64)),
                _ => {}
            }
        }
    }
    (labels, definitions)
}

fn find_elastic(pieces: &Pieces, labels: &Labels, is_global: &HashSet<&str>) -> Result<Vec<Elastic>, String> {
    let mut found = Vec::new();
    for (section, list) in pieces.iter().enumerate() {
        for (piece, p) in list.iter().enumerate() {
            let need = match p {
                Piece::Branch { kind, target, long: false } => {
                    let name = target.name.as_str();
                    let settled = *kind != BrKind::Call || !is_global.contains(name);
                    let near = labels.ids.get(name).copied().filter(|&l| settled && labels.places[l].0 == section);
                    Need::Jump(*kind, near)
                }
                Piece::Uleb { value: Uleb::Distance { to, from }, .. } => {
                    let id = |name: &String| {
                        labels.ids.get(name.as_str()).copied().ok_or_else(|| format!("unknown label '{}'", name))
                    };
                    Need::Distance { to: id(to)?, from: id(from)? }
                }
                _ => continue,
            };
            found.push(Elastic { section, piece, need });
        }
    }
    Ok(found)
}

fn first_size(p: &Piece) -> u64 {
    match p {
        Piece::Fixed { bytes, .. } => bytes.len() as u64,
        Piece::Run(run) => run.bytes.len() as u64,
        Piece::Branch { kind, long, .. } => br_len(*kind, *long) as u64,
        Piece::Uleb { value: Uleb::Const(v), .. } => u64::from(asm_uleb::len_of(*v)),
        Piece::Uleb { .. } => 1,
        Piece::Align { .. } | Piece::Label { .. } | Piece::Loc { .. } => 0,
    }
}

fn offsets(pieces: &[Piece], sizes: &[u64]) -> Vec<u64> {
    let mut end = 0u64;
    let step = |(p, size): (&Piece, &u64)| {
        let start = end;
        end = if let Piece::Align { n } = p { start.next_multiple_of(*n) } else { start + size };
        start
    };
    pieces.iter().zip(sizes).map(step).collect()
}

/// Lengthens what no longer fits; `false` = everything fits.
fn grow(
    elastic: &[Elastic],
    labels: &Labels,
    offsets: &[Vec<u64>; N_SEC],
    sizes: &mut [Vec<u64>; N_SEC],
) -> Result<bool, String> {
    let mut grown = false;
    for e in elastic {
        let size = &mut sizes[e.section][e.piece];
        let needed = match e.need {
            Need::Jump(kind, target) => {
                let end = offsets[e.section][e.piece] + br_len(kind, false) as u64;
                let near = target.is_some_and(|t| (-128..=127).contains(&(labels.places[t].1 as i64 - end as i64)));
                br_len(kind, !near) as u64
            }
            Need::Distance { to, from } => {
                u64::from(asm_uleb::len_of(asm_uleb::distance(labels.places[to], labels.places[from])?))
            }
        };
        if needed > *size {
            *size = needed;
            grown = true;
        }
    }
    Ok(grown)
}
