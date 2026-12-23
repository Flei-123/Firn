use super::path::covers;
use crate::diag::Span;

/// Why a tracked pointer or view may no longer be used.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cause {
    Inout,
    Freed,
    Grown,
    Moved,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Target {
    /// Points at the place itself (`&a`): only `inout` ends it (B1).
    Place,
    /// Points into the heap buffer the place owns: free, growth and move end it too (B5).
    Buffer,
}

#[derive(Clone, PartialEq)]
pub(super) struct Origin {
    pub owner: String,
    pub target: Target,
    pub take: Span,
    pub dead: Option<(Span, Cause)>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Entry {
    pub name: String,
    pub origin: Origin,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct State {
    pub entries: Vec<Entry>,
}

impl State {
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn forget(&mut self, name: &str) {
        self.entries.retain(|e| e.name != name);
    }

    /// The owner got a new value: the old buffer is no longer reachable through
    /// it, so a later change of the owner says nothing about these entries.
    pub fn owner_replaced(&mut self, path: &str) {
        self.entries.retain(|e| e.origin.dead.is_some() || !covers(path, &e.origin.owner));
    }

    pub fn tracks_buffers(&self) -> bool {
        self.entries.iter().any(|e| e.origin.target == Target::Buffer)
    }

    pub fn end_buffers(&mut self, path: &str, at: Span, cause: Cause) {
        for e in &mut self.entries {
            if e.origin.target == Target::Buffer && covers(path, &e.origin.owner) {
                e.origin.dead = e.origin.dead.or(Some((at, cause)));
            }
        }
    }

    pub fn merge(&mut self, other: State) {
        for o in other.entries {
            let same = |e: &&mut Entry| e.name == o.name && e.origin.owner == o.origin.owner;
            match self.entries.iter_mut().find(same) {
                Some(e) => e.origin.dead = e.origin.dead.or(o.origin.dead),
                None => self.entries.push(o),
            }
        }
    }
}
