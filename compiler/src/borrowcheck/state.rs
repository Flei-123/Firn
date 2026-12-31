//! Which value looks into which owner. A value is named by its path (`h`,
//! `h.s`, `names.[]` for the elements of a container) and may look into several
//! owners at once.

use super::path::{covers, root_of};
use crate::diag::Span;
use crate::recheck::{Reader, Writer};

/// Why a tracked pointer or view may no longer be used.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Cause {
    Inout,
    Freed,
    Grown,
    Moved,
    /// The owner left its scope.
    Left,
}

impl Cause {
    pub fn of_byte(b: u8) -> Option<Cause> {
        const ALL: [Cause; 5] = [Cause::Inout, Cause::Freed, Cause::Grown, Cause::Moved, Cause::Left];
        ALL.get(usize::from(b)).copied()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    /// Points at the place itself (`&a`): `inout`, a move and the end of the
    /// scope end it (B1).
    Place,
    /// Points into the heap buffer the place owns: free and growth end it too (B5).
    Buffer,
    /// Only in summaries and on parameters: whatever the argument itself looks into.
    Value,
    /// Only in summaries: whatever is stored in what the argument points at.
    Content,
    /// The collector object a handle holds (`handles.rs`): it never ends, and
    /// every handle of it sees what is written through one of them.
    Object,
}

impl Target {
    fn of_byte(b: u8) -> Option<Target> {
        const ALL: [Target; 5] =
            [Target::Place, Target::Buffer, Target::Value, Target::Content, Target::Object];
        ALL.get(usize::from(b)).copied()
    }
}

/// Class graphs are cyclic (`n.next.next..`): a longer name is cut here, which
/// makes the whole prefix look where its part does.
const MAX_SEGMENTS: usize = 8;

/// `name` cut after `MAX_SEGMENTS` segments, or None when it is short enough.
fn cut(name: &str) -> Option<&str> {
    name.match_indices('.').nth(MAX_SEGMENTS - 1).map(|(i, _)| &name[..i])
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Origin {
    /// A path of a local or `static`, or `#<n>` (+ path) for parameter `n`.
    pub owner: String,
    pub target: Target,
    pub take: Span,
    pub dead: Option<(Span, Cause)>,
}

impl Origin {
    pub fn new(owner: String, target: Target, take: Span) -> Origin {
        Origin { owner, target, take, dead: None }
    }

    /// For `recheck/`: what a caller reads of an origin in a summary. Its place in the
    /// callee is none of that; the caller puts in the place of the call.
    pub fn write(&self, out: &mut Writer) {
        out.text(&self.owner);
        out.byte(self.target as u8);
    }

    pub fn read(r: &mut Reader) -> Option<Origin> {
        Some(Origin::new(r.text()?.to_string(), Target::of_byte(r.byte()?)?, Span::none()))
    }

    /// Stands for something the caller of the function decides.
    pub fn symbolic(&self) -> bool {
        self.owner.starts_with('#')
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Entry {
    pub name: String,
    pub origin: Origin,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct State {
    pub entries: Vec<Entry>,
}

impl State {
    pub fn exact<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Entry> {
        self.entries.iter().filter(move |e| e.name == name)
    }

    /// `name` itself and everything inside it.
    pub fn within<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Entry> {
        self.entries.iter().filter(move |e| covers(name, &e.name))
    }

    pub fn has_root(&self, name: &str) -> bool {
        self.entries.iter().any(|e| root_of(&e.name) == name)
    }

    pub fn forget(&mut self, name: &str) {
        self.entries.retain(|e| !covers(name, &e.name));
    }

    pub fn add(&mut self, name: &str, origin: Origin) {
        let name = match cut(name) {
            // The prefix is not the object the longer name holds.
            Some(_) if origin.target == Target::Object => return,
            Some(prefix) => prefix,
            None => name,
        };
        // A value does not look into itself: nothing could end such an entry.
        if covers(name, &origin.owner) {
            return;
        }
        let same = |e: &&mut Entry| {
            e.name == name && e.origin.owner == origin.owner && e.origin.target == origin.target
        };
        match self.entries.iter_mut().find(same) {
            Some(e) => e.origin.dead = e.origin.dead.or(origin.dead),
            None => self.entries.push(Entry { name: name.to_string(), origin }),
        }
    }

    /// The owner got a new value: the old buffer is no longer reachable through
    /// it, so a later change of the owner says nothing about these entries.
    pub fn owner_replaced(&mut self, path: &str) {
        self.entries.retain(|e| e.origin.dead.is_some() || !covers(path, &e.origin.owner));
    }

    pub fn tracks_buffers(&self) -> bool {
        self.entries.iter().any(|e| e.origin.target == Target::Buffer)
    }

    /// Ends what looks into `path`. `places` also ends the references to the
    /// place itself, which only a move or the end of the scope does.
    pub fn end(&mut self, path: &str, at: Span, cause: Cause, places: bool) {
        for e in &mut self.entries {
            let hit = e.origin.target == Target::Buffer || (places && e.origin.target == Target::Place);
            if hit && covers(path, &e.origin.owner) {
                e.origin.dead = e.origin.dead.or(Some((at, cause)));
            }
        }
    }

    pub fn merge(&mut self, other: State) {
        for o in other.entries {
            let same = |e: &&mut Entry| {
                e.name == o.name && e.origin.owner == o.origin.owner && e.origin.target == o.origin.target
            };
            match self.entries.iter_mut().find(same) {
                Some(e) => e.origin.dead = e.origin.dead.or(o.origin.dead),
                None => self.entries.push(o),
            }
        }
    }
}
