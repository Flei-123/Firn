// SPDX-License-Identifier: MPL-2.0
//! Parallel register moves (cycle-safe permutations).

use super::*;

/// Is `s` a 64-bit machine register name (and therefore an operand whose
/// content other register moves can destroy)?
pub(super) fn is_reg64(s: &str) -> bool {
    matches!(
        s,
        "rax" | "rbx" | "rcx" | "rdx" | "rsi" | "rdi" | "rbp" | "rsp"
            | "r8" | "r9" | "r10" | "r11" | "r12" | "r13" | "r14" | "r15"
    )
}

/// Emits a **parallel** register move: all pairs `(target, source)` hold
/// AT THE SAME TIME, so a target may at the same time be the source of
/// another pair.
///
/// Necessary because `r8`/`r9` are argument registers 5 and 6 as well as
/// scratch registers of the allocation (`TEMP_REGS`). Moved naively one
/// after another, the fifth parameter would overwrite an argument that the
/// sixth still needs — exactly that bug made `tests/024_six_args.fi` yield
/// 13 instead of 21 without inlining.
///
/// Method: as long as a target exists that no open pair needs as a source
/// any more, that pair is printed at once. If only cycles are left, one of
/// them is broken open through `rax` — `rax` is never the home of a value
/// (neither in `CALLEE_SAVED` nor in `TEMP_REGS`).
pub(super) fn parallel_reg_moves(e: &mut Emitter, pairs: &[(String, String)]) {
    parallel_reg_moves_narrow(e, pairs, &[])
}

pub(super) fn parallel_reg_moves_narrow(e: &mut Emitter, pairs: &[(String, String)], narrow: &[String]) {
    let emit_mov = |e: &mut Emitter, z: &str, q: &str| {
        if narrow.iter().any(|n| n == z) {
            e.line(&format!("mov {}, {}", rn(z, 32), rn(q, 32)));
        } else {
            e.line(&format!("mov {}, {}", z, q));
        }
    };
    let mut open: Vec<(String, String)> =
        pairs.iter().filter(|(z, q)| z != q).cloned().collect();
    while !open.is_empty() {
        if let Some(i) = open
            .iter()
            .position(|(z, _)| !open.iter().any(|(_, q)| q == z))
        {
            let (z, q) = open.remove(i);
            emit_mov(e, &z, &q);
            continue;
        }
        // Only cycles left: rescue the old content of the target into rax, so
        // that the target becomes free; all sources that pointed at it read
        // from rax from now on.
        let (z, q) = open[0].clone();
        e.line(&format!("mov rax, {}", z));
        for (_, source) in open.iter_mut() {
            if *source == z {
                *source = "rax".to_string();
            }
        }
        emit_mov(e, &z, &q);
        open.remove(0);
    }
    // A value that stays where it is may still carry junk in the upper half.
    for (z, _) in pairs.iter().filter(|(z, q)| z == q && narrow.contains(z)) {
        emit_mov(e, z, z);
    }
}

/// `parallel_reg_moves` for SSE registers. A cycle is broken by swapping two
/// registers in place (three `xorps`), so no scratch register is needed --
/// every one of `xmm0`-`xmm7` may still hold an unread parameter.
pub(super) fn parallel_xmm_moves(e: &mut Emitter, pairs: &[(String, String)]) {
    let mut open: Vec<(String, String)> =
        pairs.iter().filter(|(z, q)| z != q).cloned().collect();
    while !open.is_empty() {
        if let Some(i) = open
            .iter()
            .position(|(z, _)| !open.iter().any(|(_, q)| q == z))
        {
            let (z, q) = open.remove(i);
            e.line(&format!("movaps {}, {}", z, q));
            continue;
        }
        // Only cycles left: swap target and source. The target now holds
        // its value; the old content of the target sits in the source, so
        // every move that read the target reads the source from now on.
        let (z, q) = open.remove(0);
        e.line(&format!("xorps {}, {}", z, q));
        e.line(&format!("xorps {}, {}", q, z));
        e.line(&format!("xorps {}, {}", z, q));
        for (_, source) in open.iter_mut() {
            if *source == z {
                *source = q.clone();
            }
        }
        open.retain(|(a, b)| a != b);
    }
}
