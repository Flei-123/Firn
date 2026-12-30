// SPDX-License-Identifier: MPL-2.0
//! Where the value of a system call argument comes from, inside one function
//! of the raw FIR (every variable still lives in a stack slot).

use crate::fir::{Func, Op, Val};
use crate::fx::{HashMap, HashSet};

/// Depth limit of the walk; loops through stack slots would not end otherwise.
const MAX_DEPTH: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Const(i128),
    /// The result of a system call of this function.
    Opened,
    /// What a call returned.
    Returned(Val),
    Param(u32),
    Other,
}

/// A place in a stack slot: the `alloca` and the constant byte offset.
type Place = (Val, i128);

pub(super) struct Origins<'a> {
    defs: HashMap<Val, &'a Op>,
    stores: HashMap<Place, Vec<Val>>,
    /// Slots that a call was handed (result slot, out parameter): its result.
    filled: HashMap<Val, Val>,
    /// Slots whose address is used for anything else.
    escaped: HashSet<Val>,
    params: u32,
}

impl<'a> Origins<'a> {
    pub fn new(f: &'a Func) -> Origins<'a> {
        let mut o = Origins {
            defs: HashMap::default(),
            stores: HashMap::default(),
            filled: HashMap::default(),
            escaped: HashSet::default(),
            params: f.params.len() as u32,
        };
        let insts = || f.blocks.iter().flat_map(|b| &b.insts);
        for inst in insts() {
            if let Some(dst) = inst.dst {
                o.defs.insert(dst, &inst.op);
            }
        }
        let mut used = Vec::new();
        for inst in insts() {
            match &inst.op {
                Op::Load { .. } => {}
                Op::Store { addr, val } => {
                    if let Some(place) = o.place(*addr) {
                        o.stores.entry(place).or_default().push(*val);
                    }
                    o.escape(*val);
                }
                // A constant offset stays inside the slot (`place`).
                Op::PtrAdd { off, .. } if o.constant(*off).is_some() => {}
                Op::Call { args, .. } => {
                    for arg in args {
                        o.fill(*arg, inst.dst);
                    }
                }
                op => {
                    used.clear();
                    op.uses(&mut used);
                    used.iter().for_each(|v| o.escape(*v));
                }
            }
        }
        o
    }

    /// The slot and offset `addr` points to, if it is one.
    fn place(&self, addr: Val) -> Option<Place> {
        match self.defs.get(&addr)? {
            Op::Alloca { .. } => Some((addr, 0)),
            Op::PtrAdd { base, off } => {
                let (slot, at) = self.place(*base)?;
                Some((slot, at + self.constant(*off)?))
            }
            _ => None,
        }
    }

    fn constant(&self, v: Val) -> Option<i128> {
        match self.defs.get(&v)? {
            Op::Const(c) => Some(*c),
            _ => None,
        }
    }

    fn escape(&mut self, v: Val) {
        if let Some((slot, _)) = self.place(v) {
            self.escaped.insert(slot);
        }
    }

    /// A call that gets a slot fills it; a second one makes it unclear whose.
    fn fill(&mut self, arg: Val, result: Option<Val>) {
        let Some((slot, _)) = self.place(arg) else { return };
        match result {
            Some(r) if !self.filled.contains_key(&slot) => {
                self.filled.insert(slot, r);
            }
            _ => {
                self.escaped.insert(slot);
            }
        }
    }

    /// The function whose result the value of `Origin::Returned` is.
    pub fn callee(&self, v: Val) -> Option<&'a str> {
        match self.defs.get(&v) {
            Some(Op::Call { name, .. }) => Some(name.as_str()),
            _ => None,
        }
    }

    pub fn of(&self, v: Val) -> Origin {
        self.walk(v, 0)
    }

    fn walk(&self, v: Val, depth: u32) -> Origin {
        if depth > MAX_DEPTH {
            return Origin::Other;
        }
        match self.defs.get(&v) {
            None if v < self.params => Origin::Param(v),
            Some(Op::Const(c)) => Origin::Const(*c),
            Some(Op::Cast { src, .. }) => self.walk(*src, depth + 1),
            Some(Op::Syscall { .. }) => Origin::Opened,
            Some(Op::Call { .. }) => Origin::Returned(v),
            Some(Op::Load { addr }) => match self.place(*addr) {
                Some(place) => self.slot(place, depth + 1),
                None => Origin::Other,
            },
            _ => Origin::Other,
        }
    }

    /// The common origin of everything ever stored into a place. A negative
    /// constant beside an opened descriptor is its "none yet" value. A place
    /// nothing is stored to was filled by the call that got the slot.
    fn slot(&self, place: Place, depth: u32) -> Origin {
        if self.escaped.contains(&place.0) {
            return Origin::Other;
        }
        let filled = self.filled.get(&place.0);
        let Some(stored) = self.stores.get(&place) else {
            return filled.map_or(Origin::Other, |r| Origin::Returned(*r));
        };
        if filled.is_some() {
            return Origin::Other;
        }
        let mut all: Option<Origin> = None;
        let mut none_yet = None;
        for val in stored {
            match self.walk(*val, depth) {
                Origin::Const(c) if c < 0 => none_yet = Some(Origin::Const(c)),
                one if all.map_or(true, |a| a == one) => all = Some(one),
                _ => return Origin::Other,
            }
        }
        all.or(none_yet).unwrap_or(Origin::Other)
    }
}
