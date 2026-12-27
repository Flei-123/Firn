// SPDX-License-Identifier: MPL-2.0
//! Linear integer constraints and the decision procedure behind contracts:
//! Fourier-Motzkin elimination over mathematical integers. It only ever
//! answers "these constraints cannot all hold"; giving up is always sound.

use std::collections::{BTreeMap, BTreeSet};

pub(super) type Atom = u32;

/// `sum(coef * atom) + constant`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Lin {
    pub terms: BTreeMap<Atom, i128>,
    pub constant: i128,
}

impl Lin {
    pub fn constant(constant: i128) -> Lin {
        Lin { terms: BTreeMap::new(), constant }
    }

    pub fn atom(a: Atom) -> Lin {
        Lin { terms: BTreeMap::from([(a, 1)]), constant: 0 }
    }

    /// `self + factor * other`; `None` when a coefficient leaves i128.
    pub fn add_scaled(&self, other: &Lin, factor: i128) -> Option<Lin> {
        let mut out = self.clone();
        out.constant = out.constant.checked_add(other.constant.checked_mul(factor)?)?;
        for (a, c) in &other.terms {
            let entry = out.terms.entry(*a).or_insert(0);
            *entry = entry.checked_add(c.checked_mul(factor)?)?;
        }
        out.terms.retain(|_, c| *c != 0);
        Some(out)
    }

    pub fn as_constant(&self) -> Option<i128> {
        self.terms.is_empty().then_some(self.constant)
    }
}

/// Elimination can grow quadratically; beyond this the answer is "unknown".
const MAX_CONSTRAINTS: usize = 300;

/// Divides by the gcd of the coefficients. Atoms are integers, so the
/// constant may be rounded towards the stronger bound.
fn tighten(mut l: Lin) -> Lin {
    let g = l.terms.values().fold(0i128, |g, c| gcd(g, *c));
    if g > 1 {
        l.terms.values_mut().for_each(|c| *c /= g);
        l.constant = -((-l.constant).div_euclid(g));
    }
    l
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 {
        a.abs()
    } else {
        gcd(b, a % b)
    }
}

/// Keeps only constraints connected to `seed` through shared atoms.
fn relevant(facts: &[Lin], seed: &Lin) -> Vec<Lin> {
    let mut atoms: BTreeSet<Atom> = seed.terms.keys().copied().collect();
    let mut used = vec![false; facts.len()];
    let mut grew = true;
    while grew {
        grew = false;
        for (i, f) in facts.iter().enumerate() {
            if !used[i] && f.terms.keys().any(|a| atoms.contains(a)) {
                used[i] = true;
                grew = true;
                atoms.extend(f.terms.keys().copied());
            }
        }
    }
    facts.iter().zip(used).filter(|(_, u)| *u).map(|(f, _)| f.clone()).collect()
}

/// The atom whose elimination creates the fewest new constraints.
fn cheapest_atom(set: &[Lin]) -> Option<Atom> {
    let mut counts: BTreeMap<Atom, (usize, usize)> = BTreeMap::new();
    for l in set {
        for (a, c) in &l.terms {
            let e = counts.entry(*a).or_default();
            if *c > 0 {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    counts.into_iter().min_by_key(|(a, (p, n))| (p * n, *a)).map(|(a, _)| a)
}

fn eliminate(set: Vec<Lin>, x: Atom) -> Vec<Lin> {
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    let mut rest = Vec::new();
    for l in set {
        match l.terms.get(&x) {
            Some(c) if *c > 0 => upper.push(l),
            Some(_) => lower.push(l),
            None => rest.push(l),
        }
    }
    for u in &upper {
        for d in &lower {
            let (cu, cd) = (u.terms[&x], -d.terms[&x]);
            let combined = Lin::default().add_scaled(u, cd).and_then(|l| l.add_scaled(d, cu));
            // A combination that overflows is dropped, which only weakens.
            if let Some(c) = combined {
                if rest.len() < MAX_CONSTRAINTS {
                    rest.push(tighten(c));
                }
            }
        }
    }
    rest
}

/// Can `facts` (each meaning `lin <= 0`) together with `extra <= 0` never
/// hold at the same time?
pub(super) fn contradicts(facts: &[Lin], extra: &Lin) -> bool {
    let mut set = relevant(facts, extra);
    set.push(tighten(extra.clone()));
    loop {
        if set.iter().any(|l| l.terms.is_empty() && l.constant > 0) {
            return true;
        }
        set.retain(|l| !l.terms.is_empty());
        match cheapest_atom(&set) {
            Some(x) => set = eliminate(set, x),
            None => return false,
        }
    }
}

/// Do the facts imply `goal <= 0`? (Its negation is `goal >= 1`.)
pub(super) fn entails(facts: &[Lin], goal: &Lin) -> bool {
    if let Some(c) = goal.as_constant() {
        return c <= 0;
    }
    match Lin::constant(1).add_scaled(goal, -1) {
        Some(negated) => contradicts(facts, &negated),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lin(terms: &[(Atom, i128)], constant: i128) -> Lin {
        Lin { terms: terms.iter().copied().collect(), constant }
    }

    #[test]
    fn chains_relations() {
        // i < n, n <= len  =>  i < len
        let facts = [lin(&[(0, 1), (1, -1)], 1), lin(&[(1, 1), (2, -1)], 0)];
        assert!(entails(&facts, &lin(&[(0, 1), (2, -1)], 1)));
        assert!(!entails(&facts, &lin(&[(0, 1), (2, -1)], 2)));
    }

    #[test]
    fn rounds_integer_bounds() {
        // 2x <= 5  =>  x <= 2
        assert!(entails(&[lin(&[(0, 2)], -5)], &lin(&[(0, 1)], -2)));
    }
}
