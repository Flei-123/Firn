// SPDX-License-Identifier: GPL-2.0-only
//! Address arithmetic that disappears into `[base, #imm]`, `[base, index, lsl #k]` and `[base, w, sxtw #k]`.

use super::facts::{is_word, Facts, Spot};
use crate::fir::{BinOp, FTy, Op, Val};
use crate::fx::HashMap;

#[derive(Clone)]
pub(crate) enum Shape {
    Imm(i64),
    /// `narrow`: the index is this 32-bit type and gets widened by the access itself
    Index { idx: Val, shift: u32, narrow: Option<FTy> },
}

#[derive(Clone)]
pub(crate) struct Address {
    pub base: Val,
    pub shape: Shape,
}

const MAX_CHAIN: usize = 8;

struct Access {
    at: Spot,
    addr: Val,
    /// log2 of the access size
    size: u32,
}

pub(super) fn analyse(cx: &Facts) -> HashMap<Val, Address> {
    let mut by_addr: HashMap<Val, Vec<Access>> = HashMap::default();
    for a in accesses(cx) {
        by_addr.entry(a.addr).or_default().push(a);
    }
    // Folding only pays when the address value itself is needed nowhere else.
    by_addr.retain(|v, list| cx.uses[*v as usize] as usize == list.len());
    let scaled = scaled_index_users(cx, &by_addr);
    let mut out = HashMap::default();
    for (v, list) in &by_addr {
        if let Some(a) = offset_form(cx, *v, list).or_else(|| index_form(cx, *v, list, &scaled)) {
            out.insert(*v, a);
        }
    }
    out
}

fn accesses(cx: &Facts) -> Vec<Access> {
    let mut out = Vec::new();
    for (bi, b) in cx.f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            if let Some(m) = super::accessed(i) {
                out.push(Access { at: (bi, ii), addr: m.addr, size: m.size });
            }
        }
    }
    out
}

fn imm_fits(c: i64, size: u32) -> bool {
    let bytes = 1i64 << size;
    (c >= 0 && c % bytes == 0 && c / bytes <= 4095) || (-256..=255).contains(&c)
}

fn holds(cx: &Facts, v: Val, from: Spot, list: &[Access]) -> bool {
    list.iter().all(|a| cx.unchanged(v, from, a.at))
}

/// `base + constant`, through a chain of such sums. The longest chain that fits wins.
fn offset_form(cx: &Facts, addr: Val, list: &[Access]) -> Option<Address> {
    let mut best = None;
    let (mut v, mut total) = (addr, 0i64);
    for _ in 0..MAX_CHAIN {
        let Some((at, base, off)) = cx.as_sum(v) else { break };
        let Some(c) = cx.consts.get(&off) else { break };
        total = total.wrapping_add(*c as i64);
        if !holds(cx, base, at, list) {
            break;
        }
        if list.iter().all(|a| imm_fits(total, a.size)) {
            best = Some(Address { base, shape: Shape::Imm(total) });
        }
        v = base;
    }
    best
}

struct Scaled {
    at: Spot,
    source: Val,
    shift: u32,
}

/// `v = source << k` or `source * 2^k`.
fn as_scaled(cx: &Facts, v: Val) -> Option<Scaled> {
    let (at, i) = cx.def(v)?;
    if !is_word(i.ty) {
        return None;
    }
    let (source, shift) = match &i.op {
        Op::Bin(BinOp::Shl, x, k) => (*x, *cx.consts.get(k)?),
        Op::Bin(BinOp::Mul, x, k) => match *cx.consts.get(k)? {
            c if c > 0 && (c & (c - 1)) == 0 => (*x, c.trailing_zeros() as i128),
            _ => return None,
        },
        _ => return None,
    };
    (1..=4).contains(&shift).then_some(Scaled { at, source, shift: shift as u32 })
}

/// How many of the foldable addresses use a value as their scaled index.
fn scaled_index_users(cx: &Facts, by_addr: &HashMap<Val, Vec<Access>>) -> HashMap<Val, u32> {
    let mut users: HashMap<Val, u32> = HashMap::default();
    for (v, list) in by_addr {
        for off in cx.as_sum(*v).map(|(_, x, y)| [x, y]).into_iter().flatten() {
            if as_scaled(cx, off).map_or(false, |s| list.iter().all(|a| a.size == s.shift)) {
                *users.entry(off).or_insert(0) += 1;
            }
        }
    }
    users
}

fn index_form(cx: &Facts, addr: Val, list: &[Access], scaled: &HashMap<Val, u32>) -> Option<Address> {
    let (at, x, y) = cx.as_sum(addr)?;
    // An address computed outside the loop stays there: the fold would keep two registers busy instead of one.
    if list.iter().any(|a| cx.depth[a.at.0] > cx.depth[at.0]) {
        return None;
    }
    let is_scaled = |v: Val| scaled.get(&v) == Some(&cx.uses[v as usize]);
    let (base, off) = if is_scaled(x) && !is_scaled(y) { (y, x) } else { (x, y) };
    if !holds(cx, base, at, list) {
        return None;
    }
    if is_scaled(off) {
        let s = as_scaled(cx, off)?;
        if list.iter().all(|a| a.size == s.shift) && holds(cx, s.source, s.at, list) {
            let shape = narrow_index(cx, s.source, s.shift, list)
                .unwrap_or(Shape::Index { idx: s.source, shift: s.shift, narrow: None });
            return Some(Address { base, shape });
        }
    }
    if cx.consts.contains_key(&off) || !holds(cx, off, at, list) {
        return None;
    }
    let shape = narrow_index(cx, off, 0, list).unwrap_or(Shape::Index { idx: off, shift: 0, narrow: None });
    Some(Address { base, shape })
}

/// The index is a 32-bit value widened just for this address.
fn narrow_index(cx: &Facts, idx: Val, shift: u32, list: &[Access]) -> Option<Shape> {
    let (at, i) = cx.def(idx)?;
    let Op::Cast { src, from } = &i.op else { return None };
    let fits = is_word(i.ty) && !from.is_float() && from.bits() == 32 && cx.used_once(idx);
    (fits && holds(cx, *src, at, list)).then_some(Shape::Index { idx: *src, shift, narrow: Some(*from) })
}
