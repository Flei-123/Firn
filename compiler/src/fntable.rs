// SPDX-License-Identifier: MPL-2.0
//! Functions by name.

use crate::fx::HashMap;
use crate::sema::FnSig;

/// What is known about every function of a program.
///
/// A partial check (`recheck/`) leaves declarations out. So every look for a
/// function goes through `get`, which reports what is missing: "there is no
/// such function" and "it was left out" have to stay apart.
#[derive(Clone, Debug)]
pub struct FnMap<V> {
    entries: HashMap<String, V>,
}

pub type FnTable = FnMap<FnSig>;

impl<V> Default for FnMap<V> {
    fn default() -> Self {
        FnMap { entries: HashMap::default() }
    }
}

impl<V> FnMap<V> {
    pub fn get(&self, name: &str) -> Option<&V> {
        let found = self.entries.get(name);
        if found.is_none() {
            crate::recheck::missed_function(name);
        }
        found
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Is there an entry already? For the declaration of a function itself,
    /// where a miss is no hint that something was left out.
    pub fn is_taken(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn insert(&mut self, name: String, value: V) {
        self.entries.insert(name, value);
    }

    /// All names of the program, for suggestions; those that were left out included.
    pub fn names(&self) -> Vec<String> {
        let mut names = crate::recheck::other_functions();
        names.retain(|n| !self.entries.contains_key(n));
        names.extend(self.entries.keys().cloned());
        names
    }
}
