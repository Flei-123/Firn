// SPDX-License-Identifier: MPL-2.0
//! The loop on 256-bit vectors in front of the SSE2 loop (`crate::wide`).

use crate::fir::{CmpOp, FTy, Op, Val};
use crate::simd::SimdKind;
use crate::vectorize::build::{Em, Shape};
use crate::vectorize::ops::pair_kind;
use crate::vectorize::{Plan, Step};

/// A shorter loop does not earn back the test, the setup and the longer scalar rest.
const MIN_CHUNKS: i128 = 8;
/// The registers `xmm4`-`xmm15` the allocator hands out, less two for intermediate results.
const REGISTERS: usize = 10;

/// The wide loop of `plan`: four vectors per pass if their values fit into the registers.
pub(crate) fn shape(plan: &Plan) -> Option<Shape> {
    if !crate::wide::enabled() {
        return None;
    }
    let bytes = plan.ebits == 8;
    let unroll = if !bytes && fits_four(plan) { 4 } else { 2 };
    Some(Shape { bits: 256, unroll })
}

/// A longer pass leaves a longer rest for the scalar loop: four vectors only up to this many
/// elements on SSE2, which is 64-bit lanes.
const NARROW_ELEMENTS: u32 = 8;

/// The loop on 128-bit vectors. Four per pass halve its counter, test and check overhead.
pub(crate) fn narrow_shape(plan: &Plan) -> Shape {
    let four = Shape { bits: 128, unroll: 4 };
    if four.elements(plan.ebits) <= NARROW_ELEMENTS && fits_four(plan) {
        return four;
    }
    Shape { bits: 128, unroll: 2 }
}

fn fits_four(plan: &Plan) -> bool {
    registers(plan, 4) <= REGISTERS
}

fn registers(plan: &Plan, unroll: usize) -> usize {
    let stores = plan.steps.iter().filter(|st| matches!(st, Step::Store { .. })).count();
    // A store that waits for the checks of its chunk keeps its value until then.
    let held = if plan.guarded() { stores } else { 0 };
    (plan.accs.len() + held) * unroll + 2 * plan.linear.len() + usize::from(plan.guarded())
}

/// Goes on when the loop is long enough and the processor has the instructions.
pub(crate) fn enter(em: &mut Em, chunks: Val) {
    let few = em.make_const(FTy::U64, MIN_CHUNKS - 1);
    let enough = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: few, b: chunks });
    em.require(enough);
    let there = em.op(FTy::Bool, Op::Simd { kind: SimdKind::HasAvx2, args: vec![], imm: 0 });
    em.require(there);
}

/// The code behind the wide loop is SSE again: every accumulator becomes one `V128`, and nothing
/// wide is alive from here on.
pub(crate) fn leave(em: &mut Em, plan: &Plan, accs: Vec<Vec<Val>>) -> Option<Vec<Vec<Val>>> {
    let mut narrow = Vec::new();
    for (a, vectors) in plan.accs.iter().zip(accs) {
        let kind = pair_kind(a.op, a.ty)?;
        let mut all = vectors[0];
        for &v in &vectors[1..] {
            all = em.vector(kind, all, v);
        }
        let halves = [0, 1].map(|half| em.simd(SimdKind::Half, vec![all], half, FTy::V128));
        narrow.push((kind, halves));
    }
    em.zero_upper();
    em.shape = narrow_shape(plan);
    Some(narrow.into_iter().map(|(kind, [low, high])| vec![em.vector(kind, low, high)]).collect())
}
