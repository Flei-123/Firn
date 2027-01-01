// SPDX-License-Identifier: MPL-2.0
//! The optimizer passes that run once, after the inliner and `promote`, in the
//! order of this file. Each looks at one function only, so the chain runs per
//! function: on several threads and through the function cache.

use crate::fir::Func;
use crate::opt::{
    fuse_checks, optimize_func, phi_check, remove_dead_insts, remove_unreachable_blocks, OptConfig, OptStats, PassClock,
};

/// What has to be tidied up after a pass changed a function.
#[derive(Clone, Copy)]
enum Tidy {
    Nothing,
    DeadInsts,
    BlocksAndInsts,
}

struct Late {
    name: &'static str,
    /// Target and environment switches beyond `cfg.runs(name)`.
    applies: fn() -> bool,
    /// Passes that must not touch `secret` values or `#[constant_time]` code.
    skips_secret: bool,
    run: fn(&mut Func) -> usize,
    tidy: Tidy,
}

fn native() -> bool {
    crate::target::native_machine()
}

fn x86() -> bool {
    crate::target::x86_64_machine()
}

const PASSES: &[Late] = &[
    // r837: 32-bit rotate recognition. After the fixpoint and the inliner (the shift counts are
    // constants by now), before `fuse-checks`; the five operations of the old expression die in `dce`.
    // x86-64: `ror r32` also covers the plain `u32` form (`rotate::run_u32`), so the pass runs there too.
    Late {
        name: "rotate",
        applies: native,
        skips_secret: true,
        run: |f| crate::rotate::run(f) + if x86() { crate::rotate::run_u32(f) } else { 0 },
        tidy: Tidy::DeadInsts,
    },
    Late {
        name: "rotl",
        applies: || crate::rotl::enabled() && native(),
        skips_secret: true,
        run: |f| crate::rotl::run(f),
        tidy: Tidy::DeadInsts,
    },
    Late {
        name: "truncmask",
        applies: || crate::truncmask::enabled() && native(),
        skips_secret: true,
        run: |f| crate::truncmask::run(f),
        tidy: Tidy::DeadInsts,
    },
    Late {
        name: "ifconv",
        applies: || crate::ifconv::enabled() && native(),
        skips_secret: true,
        run: |f| crate::ifconv::run(f),
        tidy: Tidy::BlocksAndInsts,
    },
    // GAPS: bit-select / majority identities (SHA-2 `ch` and `maj`).
    Late { name: "bitsel", applies: native, skips_secret: true, run: |f| crate::bitsel::run(f), tidy: Tidy::DeadInsts },
    Late { name: "bswapload", applies: native, skips_secret: true, run: |f| crate::bswapload::run(f), tidy: Tidy::DeadInsts },
    Late {
        name: "wrapbr",
        applies: native,
        skips_secret: false,
        run: |f| usize::from(crate::wrapbr::run(f)),
        tidy: Tidy::DeadInsts,
    },
    // Before the address passes, which then shape the four copies.
    Late {
        name: "unroll-runtime",
        applies: native,
        skips_secret: true,
        run: |f| crate::unroll_runtime::run(f),
        tidy: Tidy::BlocksAndInsts,
    },
    Late {
        name: "scalephi",
        applies: native,
        skips_secret: false,
        run: |f| usize::from(crate::scalephi::run(f)),
        tidy: Tidy::DeadInsts,
    },
    Late {
        name: "addrcopy",
        applies: x86,
        skips_secret: false,
        run: |f| usize::from(crate::addrcopy::run(f)),
        tidy: Tidy::DeadInsts,
    },
    Late { name: "loadsink", applies: x86, skips_secret: false, run: |f| crate::loadsink::run(f), tidy: Tidy::Nothing },
    // Late: every range and check analysis reads branches, not switches.
    Late {
        name: "switchform",
        applies: native,
        skips_secret: true,
        run: |f| crate::switchform::run(f),
        tidy: Tidy::BlocksAndInsts,
    },
    // Behind `switchform`, which reads compare chains with their shared booleans.
    Late { name: "cmpclone", applies: x86, skips_secret: true, run: |f| crate::cmpclone::run(f), tidy: Tidy::DeadInsts },
    // r806: the very last step, once per function. Earlier it would hide the checks from `bce`
    // and the range analysis, and from the inliner's size heuristic.
    Late {
        name: "fuse-checks",
        applies: || true,
        skips_secret: true,
        run: |f| fuse_checks(f),
        tidy: Tidy::Nothing,
    },
];

fn chain(f: &mut Func, st: &mut OptStats, cfg: &OptConfig, clk: &mut PassClock) {
    if cfg.runs("loopver") {
        let t = std::time::Instant::now();
        let changed = crate::loopver::run(f);
        if changed {
            phi_check(f, "loopver");
            optimize_func(f, st, cfg, clk);
        }
        clk.add2("loopver", t, changed);
    }
    if cfg.runs("loopcarry") && !f.constant_time && f.secret.is_empty() {
        let t = std::time::Instant::now();
        let n = carry_loops(f, st, cfg, clk);
        clk.add2("loopcarry", t, n > 0);
    }
    if cfg.runs("unroll") {
        let t = std::time::Instant::now();
        let n = crate::unroll::run_partial(f);
        if n > 0 {
            phi_check(f, "unroll");
            optimize_func(f, st, cfg, clk);
        }
        clk.add2("unroll", t, n > 0);
    }
    for p in PASSES {
        if !cfg.runs(p.name) || !(p.applies)() || (p.skips_secret && (f.constant_time || !f.secret.is_empty())) {
            continue;
        }
        let t = std::time::Instant::now();
        let n = (p.run)(f);
        if n > 0 {
            match p.tidy {
                Tidy::Nothing => {}
                Tidy::DeadInsts => {
                    remove_dead_insts(f, st);
                }
                Tidy::BlocksAndInsts => {
                    remove_unreachable_blocks(f, st);
                    remove_dead_insts(f, st);
                }
            }
        }
        phi_check(f, p.name);
        clk.add2(p.name, t, n > 0);
    }
}

/// A loop is rotated only where that lets a load go.
fn carry_loops(f: &mut Func, st: &mut OptStats, cfg: &OptConfig, clk: &mut PassClock) -> usize {
    let mut n = crate::loopcarry::run(f);
    let heads = crate::loopcarry::wants_rotation(f);
    if !heads.is_empty() {
        let mut g = f.clone();
        crate::promote::rotate_loops(&mut g, &heads, &Default::default());
        optimize_func(&mut g, st, cfg, clk);
        let more = crate::loopcarry::run(&mut g);
        if more > 0 && g.verify_phis().is_ok() {
            *f = g;
            n += more;
        }
    }
    if n > 0 {
        phi_check(f, "loopcarry");
        optimize_func(f, st, cfg, clk);
    }
    n
}

fn cached_chain(f: &mut Func, st: &mut OptStats, cfg: &OptConfig, clk: &mut PassClock) {
    let mut unsettled = false;
    crate::fncache::opt_memo::memo(b"late", f, st, &mut unsettled, |f, st, _| chain(f, st, cfg, clk));
}

/// Runs the chain over every function. Pass timings force the serial path.
pub(crate) fn run_all(funcs: &mut [Func], st: &mut OptStats, cfg: &OptConfig, clk: &mut PassClock) {
    if clk.on || crate::parfn::threads() <= 1 {
        for f in funcs.iter_mut() {
            cached_chain(f, st, cfg, clk);
        }
        return;
    }
    let tasks: Vec<(&mut Func, usize)> = funcs.iter_mut().map(|f| (f, 1usize)).collect();
    let sum = crate::parfn::run(tasks, |f, s| cached_chain(f, s, cfg, &mut PassClock::default()));
    st.add(&sum);
}
