// SPDX-License-Identifier: MPL-2.0
//! What is known at one program point. A value that may change is never
//! forgotten fact by fact: it gets a new name, and the old facts keep talking
//! about the old value.

use crate::fx::{HashMap, HashSet};

use super::linear::{self, Atom, Lin};

#[derive(Clone, Default)]
pub(super) struct Env {
    /// Current version of every name that has been written.
    pub versions: HashMap<String, u32>,
    /// Version of everything reachable through memory (fields, lengths,
    /// address-taken locals): any write or unknown call replaces it.
    pub epoch: u32,
    /// Each means `lin <= 0`.
    pub facts: Vec<Lin>,
    /// Conditions that are no linear arithmetic, by spelling and polarity.
    pub truths: Vec<(String, bool)>,
}

/// Names, atoms and their type bounds, shared by all program points.
#[derive(Default)]
pub(super) struct Atoms {
    ids: HashMap<String, Atom>,
    shown: Vec<String>,
    bounds: Vec<Lin>,
    version: u32,
}

impl Atoms {
    pub fn fresh_version(&mut self) -> u32 {
        self.version += 1;
        self.version
    }

    /// The atom for `key`; a new one is bounded by its type's range.
    pub fn intern(&mut self, key: String, shown: &str, range: (i128, i128)) -> Atom {
        if let Some(a) = self.ids.get(&key) {
            return *a;
        }
        let a = self.shown.len() as Atom;
        self.ids.insert(key, a);
        self.shown.push(shown.to_string());
        let x = Lin::atom(a);
        self.bounds.extend(Lin::constant(range.0).add_scaled(&x, -1));
        self.bounds.extend(x.add_scaled(&Lin::constant(range.1), -1));
        a
    }

    /// A value nothing is known about beyond its type.
    pub fn unknown(&mut self, shown: &str, range: (i128, i128)) -> Lin {
        let v = self.fresh_version();
        Lin::atom(self.intern(format!("?{v}"), shown, range))
    }

    fn known(&self, env: &Env) -> Vec<Lin> {
        env.facts.iter().chain(&self.bounds).cloned().collect()
    }

    pub fn entails(&self, env: &Env, goal: &Lin) -> bool {
        linear::entails(&self.known(env), goal)
    }

    /// The facts that mention a value of `goal`, spelled out for a message.
    pub fn describe(&self, env: &Env, goals: &[Lin]) -> String {
        let mut seen = HashSet::default();
        let parts: Vec<String> = env
            .facts
            .iter()
            .filter(|f| goals.iter().any(|g| f.terms.keys().any(|a| g.terms.contains_key(a))))
            .map(|f| self.show(f))
            .filter(|s| seen.insert(s.clone()))
            .take(6)
            .collect();
        if parts.is_empty() {
            "nothing".to_string()
        } else {
            parts.join(", ")
        }
    }

    /// `lin <= 0` as `left <= right` with no negative coefficients.
    fn show(&self, l: &Lin) -> String {
        let side = |sign: i128| {
            let mut parts: Vec<String> = l
                .terms
                .iter()
                .filter(|(_, c)| (**c * sign) > 0)
                .map(|(a, c)| match c.abs() {
                    1 => self.shown[*a as usize].clone(),
                    k => format!("{k} * {}", self.shown[*a as usize]),
                })
                .collect();
            if (l.constant * sign) > 0 || parts.is_empty() {
                parts.push(if (l.constant * sign) > 0 { l.constant.abs().to_string() } else { "0".to_string() });
            }
            parts.join(" + ")
        };
        format!("{} <= {}", side(1), side(-1))
    }
}

impl Env {
    pub fn version_of(&self, name: &str) -> u32 {
        self.versions.get(name).copied().unwrap_or(0)
    }

    pub fn assigned(&mut self, name: &str, atoms: &mut Atoms) {
        self.versions.insert(name.to_string(), atoms.fresh_version());
    }

    pub fn memory_written(&mut self, atoms: &mut Atoms) {
        self.epoch = atoms.fresh_version();
    }

    /// Everything may have changed (code the walk does not look into).
    pub fn havoc(&mut self, names: &HashSet<String>, atoms: &mut Atoms) {
        for n in names {
            self.assigned(n, atoms);
        }
        self.memory_written(atoms);
    }

    /// State after two branches that both continue: facts from before the
    /// branch, and new names for whatever either of them changed.
    pub fn join(&mut self, a: &Env, b: &Env, atoms: &mut Atoms) {
        let names: Vec<String> = a.versions.keys().chain(b.versions.keys()).cloned().collect();
        for n in names {
            let before = self.version_of(&n);
            if a.version_of(&n) != before || b.version_of(&n) != before {
                self.assigned(&n, atoms);
            }
        }
        if a.epoch != self.epoch || b.epoch != self.epoch {
            self.memory_written(atoms);
        }
    }
}
