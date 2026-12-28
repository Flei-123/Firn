// SPDX-License-Identifier: MPL-2.0
//! The file that keeps the program of a full build (`objects/<key>.fir`).
//!
//! `MAGIC | checksum | body`; the body names the state of `recheck/` it belongs
//! to, then come the tables and every function with its length in front, so
//! that they can be read on several threads.

use super::tables::{self, Tables};
use crate::buildcache::{self, fast_sum};
use crate::fir::{Func, Module};
use crate::fncache::wire::{Reader, Wire};
use crate::recheck::Slot;
use std::ops::Range;
use std::path::PathBuf;

const MAGIC: &[u8; 8] = b"FIRNKP01";
const HEAD: usize = MAGIC.len() + size_of::<u64>();

pub(super) struct Kept {
    pub tables: Tables,
    pub functions: Functions,
}

/// In the order of the program.
pub(super) struct Functions {
    pub names: Vec<String>,
    bytes: Vec<u8>,
    /// where in `bytes` each one is
    bodies: Vec<Range<usize>>,
}

impl Functions {
    /// `None` for a damaged file.
    pub fn read(&self, number: usize) -> Option<Func> {
        Func::get(&mut Reader::new(&self.bytes[self.bodies[number].clone()]))
    }
}

fn path(slot: &Slot) -> PathBuf {
    buildcache::objects_dir(slot.dir).join(format!("{}.fir", slot.key))
}

/// `state`: the checksum of the state of `recheck/`.
pub(super) fn store(slot: &Slot, state: u64, module: &Module) {
    buildcache::write_atomic(slot.dir, &path(slot), &encode(state, module));
}

fn encode(state: u64, module: &Module) -> Vec<u8> {
    let bodies = crate::parfn::map_slice(&module.funcs, |f| {
        let mut out = Vec::new();
        f.put(&mut out);
        out
    });
    let mut out = vec![0; HEAD];
    state.put(&mut out);
    tables::collect(module).put(&mut out);
    module.funcs.len().put(&mut out);
    for (f, body) in module.funcs.iter().zip(&bodies) {
        f.name.put(&mut out);
        body.len().put(&mut out);
        out.extend_from_slice(body);
    }
    let sum = fast_sum(&out[HEAD..]);
    out[..MAGIC.len()].copy_from_slice(MAGIC);
    out[MAGIC.len()..HEAD].copy_from_slice(&sum.to_le_bytes());
    out
}

pub(super) fn load(slot: &Slot) -> Option<Kept> {
    let path = path(slot);
    let kept = decode(std::fs::read(&path).ok()?, || crate::recheck::state_sum(slot))?;
    buildcache::touch(&path);
    Some(kept)
}

/// `None` if the bytes are damaged or belong to another state than `state()`.
fn decode(bytes: Vec<u8>, state: impl FnOnce() -> Option<u64>) -> Option<Kept> {
    let sum = bytes.strip_prefix(MAGIC)?.first_chunk::<8>()?;
    if u64::from_le_bytes(*sum) != fast_sum(&bytes[HEAD..]) {
        return None;
    }
    let mut r = Reader::new(&bytes[HEAD..]);
    if u64::get(&mut r)? != state()? {
        return None;
    }
    let tables = Tables::get(&mut r)?;
    let count = usize::get(&mut r)?;
    let (mut names, mut bodies) = (Vec::new(), Vec::new());
    for _ in 0..count {
        names.push(String::get(&mut r)?);
        let size = usize::get(&mut r)?;
        let start = bytes.len() - r.rest();
        r.take(size)?;
        bodies.push(start..start + size);
    }
    r.done().then_some(())?;
    Some(Kept { tables, functions: Functions { names, bytes, bodies } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{FTy, Op, Term};

    fn function(name: &str, value: i128) -> Func {
        let mut f = Func::new(name, Vec::new(), FTy::I64);
        let v = f.push(0, FTy::I64, Op::Const(value));
        f.set_term(0, Term::Ret(Some(v)));
        f
    }

    fn program() -> Module {
        Module { funcs: vec![function("first", 1), function("second", 2)] }
    }

    #[test]
    fn keeps_every_function() {
        let module = program();
        let kept = decode(encode(7, &module), || Some(7)).expect("readable");
        assert_eq!(kept.functions.names, ["first", "second"]);
        for (i, f) in module.funcs.iter().enumerate() {
            assert_eq!(format!("{:?}", kept.functions.read(i).expect("whole")), format!("{f:?}"));
        }
    }

    #[test]
    fn rejects_damage_and_foreign_states() {
        let bytes = encode(7, &program());
        assert!(decode(bytes.clone(), || Some(8)).is_none());
        assert!(decode(bytes[..bytes.len() - 1].to_vec(), || Some(7)).is_none());
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 1;
            assert!(decode(damaged, || Some(7)).is_none(), "byte {at}");
        }
    }
}
