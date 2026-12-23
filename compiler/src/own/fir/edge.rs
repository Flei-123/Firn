use super::flow::{CellVal, Cells, Flow};
use super::index::Bits;
use super::live::{cell_handles, Ctx, Free, Handle};

/// Frees for objects that are alive when `p` ends but dead on one of its
/// outgoing edges. `p` with a single successor never matches: everything alive
/// at its end is alive on that edge. Returns false if a living root had no handle.
pub(super) fn deaths(cx: &Ctx, fl: &Flow, ins: &[Bits], outs: &[Bits], ends: &[Option<Cells>], frees: &mut Vec<Free>) -> bool {
    let mut complete = true;
    for &bi in cx.ix.rpo.iter() {
        for &p in cx.ix.preds[bi].iter() {
            let Some(end) = ends[p].as_ref().or(fl.cin[p].as_ref()) else { continue };
            if skipped(cx, fl, p, bi) || !cx.carried(&outs[p], end) || cx.carried(&cx.live_on_edge(p, bi, ins), end) {
                continue;
            }
            let Some(handle) = handle(cx, fl, &outs[p], end) else {
                complete &= !cx.root_alive(fl, &outs[p], end);
                continue;
            };
            let own_block = cx.ix.preds[bi].len() == 1 && !cx.f.blocks[bi].has_phi();
            frees.push(Free { block: bi, pos: 0, handle, site: cx.site, mixed: false, from: (!own_block).then_some(p) });
        }
    }
    complete
}

/// A back edge turns the current label of an object into its old one, so the
/// label state at the end of `p` does not describe what the loop head sees.
fn skipped(cx: &Ctx, fl: &Flow, p: usize, bi: usize) -> bool {
    cx.ix.succs[p].len() < 2 || (cx.sel.seed.is_none() && fl.labels.as_ref().is_some_and(|l| l.ages(p, bi)))
}

fn handle(cx: &Ctx, fl: &Flow, out: &Bits, end: &[CellVal]) -> Option<Handle> {
    let val = cx.items.val.iter().find(|(&v, &i)| out.get(i) && cx.sel.must_val(fl, v)).map(|(&v, _)| Handle::Val(v));
    if val.is_some() || (cx.sel.seed.is_some() && !cell_handles(fl, cx.site)) {
        return val;
    }
    cx.items.cell.iter().find(|(&c, &i)| out.get(i) && cx.must_cell(end, c)).map(|(&c, _)| Handle::Cell(c))
}
