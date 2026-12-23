// SPDX-License-Identifier: GPL-2.0-only
//! A slot that is read right after it was written.

/// Parses `str|ldr <reg>, [sp, #<off>]` (no write-back) into (mnemonic, reg, rest-of-operand).
fn sp_slot(line: &str) -> Option<(&str, &str, &str)> {
    let t = line.strip_prefix("    ")?;
    let (mn, rest) = t.split_once(' ')?;
    if mn != "str" && mn != "ldr" {
        return None;
    }
    let (reg, addr) = rest.split_once(", ")?;
    if !addr.starts_with("[sp") || addr.ends_with('!') || !addr.ends_with(']') {
        return None;
    }
    Some((mn, reg, addr))
}

/// Text peephole: `str r,[sp,#o]` directly followed (only `.loc` lines between) by `ldr r,[sp,#o]` drops the
/// load (the value is still in `r`); `ldr r2,[sp,#o]` of the same slot becomes `mov r2, r` for x/w registers.
/// A label or any other instruction between the two keeps the pair untouched.
pub(super) fn reuse_stored_value(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut owned: Vec<(usize, String)> = Vec::new();
    // index in `out` of the last str, valid while only .loc lines followed
    let mut last_str: Option<usize> = None;
    for line in text.lines() {
        if line.starts_with("    .loc ") {
            out.push(line);
            continue;
        }
        if let (Some((mn, reg, addr)), Some(si)) = (sp_slot(line), last_str) {
            if mn == "ldr" {
                if let Some((_, sreg, saddr)) = sp_slot(out[si]) {
                    if saddr == addr {
                        if sreg == reg {
                            continue; // value still in the register
                        }
                        let c0 = sreg.as_bytes()[0];
                        if c0 == reg.as_bytes()[0] && (c0 == b'x' || c0 == b'w') {
                            owned.push((out.len(), format!("    mov {}, {}", reg, sreg)));
                            out.push("");
                            last_str = None;
                            continue;
                        }
                    }
                }
            }
        }
        last_str = match sp_slot(line) {
            Some(("str", _, _)) => Some(out.len()),
            _ => None,
        };
        out.push(line);
    }
    let mut r = String::with_capacity(text.len());
    let mut oi = 0;
    for (i, l) in out.iter().enumerate() {
        if oi < owned.len() && owned[oi].0 == i {
            r.push_str(&owned[oi].1);
            oi += 1;
        } else {
            r.push_str(l);
        }
        r.push('\n');
    }
    r
}
