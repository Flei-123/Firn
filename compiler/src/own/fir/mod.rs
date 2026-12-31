pub(crate) mod append;
pub(crate) mod bits;
pub(crate) mod borrow;
pub(crate) mod budget;
pub(crate) mod carried;
pub(crate) mod edge;
pub(crate) mod flow;
pub(crate) mod glue;
pub(crate) mod index;
pub(crate) mod insert;
pub(crate) mod parent_child;
pub(crate) mod live;
pub(crate) mod prep;
pub(crate) mod quiet;
pub(crate) mod registry;
pub(crate) mod reuse;
pub(crate) mod reuse_apply;
pub(crate) mod sites;
pub(crate) mod slots;
pub(crate) mod summary;
pub(crate) mod tree;

use crate::fir::{Module, Op};
use crate::opt::Level;

pub(crate) fn active(level: Level) -> bool {
    super::enabled()
        && level != Level::Dev
        && matches!(crate::target::active(), crate::target::Target::X86_64 | crate::target::Target::Aarch64)
        && !crate::prof::is_kernel()
        && std::env::var_os("FIRN_OWN_NO_FIR").is_none()
}

pub(crate) fn root_names() -> Vec<String> {
    if super::enabled() {
        registry::root_names()
    } else {
        Vec::new()
    }
}

/// Does the program need `root_names` because `f` allocates?
pub(crate) fn wants_runtime(f: &crate::fir::Func) -> bool {
    super::enabled()
        && f.blocks.iter().flat_map(|b| &b.insts).any(|i| matches!(&i.op, Op::Call { name, .. } if registry::allocates(name.as_str())))
}

pub(crate) fn prepare(m: &mut Module) {
    let defined: crate::fx::HashSet<String> = m.funcs.iter().map(|f| f.name.clone()).collect();
    let renames: Vec<(&str, &str)> = registry::RENAMES.iter().copied().filter(|(_, to)| defined.contains(*to)).collect();
    for f in m.funcs.iter_mut() {
        if registry::producer(&f.name).is_some() {
            f.inline_hint = Some(false);
        }
        if renames.iter().any(|(_, to)| *to == f.name) {
            continue;
        }
        for b in f.blocks.iter_mut() {
            for inst in b.insts.iter_mut() {
                if let Op::Call { name, .. } = &mut inst.op {
                    if let Some((_, to)) = renames.iter().find(|(from, _)| *from == name.as_str()) {
                        *name = to.to_string();
                    }
                }
            }
        }
    }
}

pub(crate) fn run(m: &mut Module) {
    let mode = super::mode();
    let free_fn = registry::free_fn(mode);
    if !m.funcs.iter().any(|f| f.name == free_fn) {
        return;
    }
    run_frees(m, mode, free_fn);
    append::run(m, registry::drop_fn(registry::Drop::Block, super::Mode::On), registry::drop_fn(registry::Drop::Block, super::Mode::Check));
}

fn run_frees(m: &mut Module, mode: super::Mode, free_fn: &'static str) {
    let owner_fn = registry::drop_fn(registry::Drop::SlotsOwner, mode);
    let owner_fn = if m.funcs.iter().any(|f| f.name == owner_fn) { owner_fn } else { free_fn };
    let tree_fn = registry::drop_fn(registry::Drop::Tree, mode);
    let tree_on = m.funcs.iter().any(|f| f.name == tree_fn);
    let reuse_on = matches!(mode, super::Mode::On | super::Mode::Strict) && std::env::var_os("FIRN_OWN_NO_REUSE").is_none();
    let reuse_calls = m.funcs.iter().any(|f| f.name == registry::REUSE_ALLOC);
    let t0 = std::time::Instant::now();
    let (mut sites, mut frees, mut reuses) = (0usize, 0usize, 0usize);
    let base: Vec<usize> = (0..m.funcs.len()).filter(|&i| has_producer_call(&m.funcs[i])).collect();
    if base.is_empty() {
        report(sites, frees, reuses, t0);
        return;
    }
    let ts = std::time::Instant::now();
    let mut cache = prep::Cache::new(m.funcs.len());
    let (mut sums, roots, st) = summary::compute(m, &base, &cache);
    if tree_on {
        tree::compute(m, &cache, &mut sums);
    }
    cache.clear();
    let sum_ms = ts.elapsed().as_millis();
    let quiet = if reuse_on && std::env::var_os("FIRN_OWN_NO_QUIET").is_none() { quiet::Quiet::compute(m) } else { quiet::Quiet::none() };
    let ta = std::time::Instant::now();
    let plans = {
        let m: &Module = m;
        let budget = budget::Budget::new(analysis_budget());
        crate::parfn::map_weighted(&roots, |&fi| crate::parfn::weight(&m.funcs[fi]), |&fi| {
            let _lease = budget.acquire(state_cost(&m.funcs[fi]));
            analyze(m, fi, &cache, &sums, reuse_on, reuse_calls, &quiet)
        })
    };
    let ana_ms = ta.elapsed().as_millis();
    let defined: crate::fx::HashSet<String> = m.funcs.iter().map(|f| f.name.clone()).collect();
    let mut reverted = 0usize;
    let window = root_window();
    let mut glue_fns = std::collections::BTreeMap::new();
    for (pos, (&fi, plan)) in roots.iter().zip(plans).enumerate() {
        let f = &mut m.funcs[fi];
        sites += plan.sites;
        let mut plan = plan;
        if plan.pending.is_some() && std::env::var_os("FIRN_OWN_TRACE").is_some() {
            let kinds = plan.pending.as_ref().map(|p| format!("{:?}", p.1)).unwrap_or_default();
            eprintln!("ownership fir: root {} {} {}", pos, f.name, kinds);
        }
        if pos < window.0 || pos >= window.1 {
            plan.pending = None;
        }
        if revert_calls(f, &plan.kept, &defined) {
            reverted += 1;
        }
        if let Some((d, drops, plans, allocs, exits)) = plan.pending {
            let Some(sl) = plan.sl.as_ref() else { continue };
            let drop_fn = |d: registry::Drop| match d {
                registry::Drop::SlotsOwner => owner_fn,
                registry::Drop::Tree => tree_fn,
                registry::Drop::Block | registry::Drop::Linked => free_fn,
            };
            let fns: Vec<String> = drops
                .iter()
                .enumerate()
                .map(|(k, d)| plan.glue.get(&k).map_or_else(|| drop_fn(*d).to_string(), |g| g.emit(&drop_fn, &mut glue_fns)))
                .collect();
            let marked: crate::fx::HashSet<usize> = plans.iter().map(|p| p.free).collect();
            let (n, handles) = insert::apply(f, sl, &d, &fns, &marked);
            frees += n;
            reuses += reuse_apply::apply(f, &plans, &allocs, &handles, &exits, free_fn);
            frees += insert::apply_on_edges(f, sl, &d, &fns);
        }
    }
    glue::add_to(m, glue_fns);
    if std::env::var_os("FIRN_OWN_STATS").is_some() {
        eprintln!(
            "ownership fir: summaries {} ms ({} borrow evals in {} rounds, {} fresh evals, {} quiet functions), {} roots analyzed in {} ms",
            sum_ms,
            st.borrow_evals,
            st.rounds,
            st.fresh_evals,
            quiet.len(),
            roots.len(),
            ana_ms
        );
    }
    report(sites, frees, reuses, t0);
    if std::env::var_os("FIRN_OWN_STATS").is_some() {
        eprintln!("ownership fir: reverted calls in {} functions", reverted);
    }
}

fn state_cost(f: &crate::fir::Func) -> usize {
    f.blocks.len().saturating_mul(f.val_types.len())
}

fn analysis_budget() -> usize {
    std::env::var("FIRN_OWN_BUDGET").ok().and_then(|v| v.parse().ok()).unwrap_or(8_000_000)
}

fn root_window() -> (usize, usize) {
    let parse = |v: &str| -> Option<(usize, usize)> {
        let (lo, hi) = v.split_once(':')?;
        Some((lo.parse().ok()?, hi.parse().ok()?))
    };
    std::env::var("FIRN_OWN_ROOT_WINDOW").ok().and_then(|v| parse(&v)).unwrap_or((0, usize::MAX))
}

struct Plan {
    kept: crate::fx::HashSet<(usize, usize)>,
    pending: Option<(Vec<live::Free>, Vec<registry::Drop>, Vec<reuse::Plan>, Vec<reuse::Alloc>, Vec<Vec<(usize, usize)>>)>,
    glue: crate::fx::HashMap<usize, glue::Glue>,
    sl: Option<slots::Slots>,
    sites: usize,
}

fn analyze(m: &Module, fi: usize, cache: &prep::Cache, sums: &summary::Summaries, reuse_on: bool, reuse_calls: bool, quiet: &quiet::Quiet) -> Plan {
    if summary::skipped(&m.funcs[fi]) {
        return Plan { kept: Default::default(), pending: None, glue: Default::default(), sl: None, sites: 0 };
    }
    let p = cache.get(m, fi);
    let plan = analyze_prepared(m, fi, &p, sums, reuse_on, reuse_calls, quiet);
    drop(p);
    cache.evict(fi);
    plan
}

fn analyze_prepared(m: &Module, fi: usize, p: &prep::Prep, sums: &summary::Summaries, reuse_on: bool, reuse_calls: bool, quiet: &quiet::Quiet) -> Plan {
    let f = &m.funcs[fi];
    let mut plan = Plan { kept: Default::default(), pending: None, glue: Default::default(), sl: None, sites: 0 };
    let (ix, sl) = (&p.ix, &p.sl);
    let mut fl = flow::Flow::build_carried(f, p, sums);
    if fl.sites.is_empty() || fl.sites.len().saturating_mul(f.inst_count()) > summary::MAX_SITE_WORK {
        return plan;
    }
    plan.sites = fl.sites.len();
    if let Some(linked) = parent_child::linked_flow(f, p, &fl, sums) {
        fl = linked;
    }
    if !sums.tree.is_empty() {
        tree::mark(f, p, &mut fl, sums);
    }
    let (mut d, mut freed) = live::deaths(f, ix, sl, &mut fl, sums);
    let classes = if reuse_on { Some(reuse::site_classes(f, ix, &fl.sites, &fl.drops, &fl.site_at)) } else { None };
    let extra = live::carried_deaths(f, ix, sl, &mut fl, sums, &d, &mut freed, classes.as_deref());
    d.extend(extra);
    for (&at, &k) in fl.site_at.iter() {
        if freed[k] {
            plan.kept.insert(at);
        }
    }
    let (plans, allocs) = if reuse_on {
        let classes = classes.unwrap_or_default();
        let mut allocs = reuse::allocs(f, ix, reuse_calls);
        // A reused block keeps its old fields. The glue reads the fields of a
        // parent, even on a path that leaves before they are written.
        allocs.retain(|a| !fl.site_at.iter().any(|(at, k)| at.0 == a.take && fl.drops[*k] == registry::Drop::Linked));
        (reuse::plan(f, ix, &d, &classes, &allocs, quiet), allocs)
    } else {
        (Vec::new(), Vec::new())
    };
    let linked = (0..fl.sites.len()).filter(|&k| fl.drops[k] == registry::Drop::Linked);
    plan.glue = linked.filter_map(|k| glue::Glue::of_site(&fl, k).map(|g| (k, g))).collect();
    let exits: Vec<Vec<(usize, usize)>> = plans.iter().map(|q| reuse::side_exits(ix, &q.path)).collect();
    plan.pending = Some((d, fl.drops.clone(), plans, allocs, exits));
    plan.sl = Some(p.sl.clone());
    plan
}

fn revert_calls(f: &mut crate::fir::Func, kept: &crate::fx::HashSet<(usize, usize)>, defined: &crate::fx::HashSet<String>) -> bool {
    let mut any = false;
    for (bi, b) in f.blocks.iter_mut().enumerate() {
        for (ii, inst) in b.insts.iter_mut().enumerate() {
            if kept.contains(&(bi, ii)) {
                continue;
            }
            if let Op::Call { name, .. } = &mut inst.op {
                if let Some((from, _)) = registry::RENAMES.iter().find(|(_, to)| *to == name.as_str()) {
                    // The analysis read this call as a fresh copy. `__str_concat` may hand a part
                    // back, so it must not return where a part may get freed.
                    let may_hand_back_freed = *from == "__str_concat" && !kept.is_empty();
                    if defined.contains(*from) && !may_hand_back_freed {
                        *name = from.to_string();
                        any = true;
                    }
                }
            }
        }
    }
    any
}

fn has_producer_call(f: &crate::fir::Func) -> bool {
    f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(&i.op, Op::Call { name, .. } if registry::producer(name).is_some() || registry::is_gc_alloc(name))))
}

fn report(sites: usize, frees: usize, reuses: usize, t0: std::time::Instant) {
    if std::env::var_os("FIRN_OWN_STATS").is_some() {
        eprintln!("ownership fir: {} sites, {} frees, {} reuses, {} ms", sites, frees, reuses, t0.elapsed().as_millis());
    }
}
