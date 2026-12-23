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
/// load (the value is still in `r`); for `ldr r2,[sp,#o]` and for `w` registers a `mov` takes its place.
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
                        let c0 = sreg.as_bytes()[0];
                        // `ldr w` clears the upper half, which `str w` never looked at: that one needs its `mov`.
                        if sreg == reg && c0 != b'w' {
                            continue;
                        }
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

#[cfg(test)]
mod tests {
    use super::reuse_stored_value;

    fn after_store(store: &str, load: &str) -> String {
        reuse_stored_value(&format!("    str {}, [sp, #8]\n    ldr {}, [sp, #8]\n", store, load)).lines().skip(1).collect()
    }

    #[test]
    fn a_reload_of_a_stored_value_leaves_memory_alone() {
        assert_eq!(after_store("x9", "x9"), "");
        assert_eq!(after_store("x9", "x1"), "    mov x1, x9");
        assert_eq!(after_store("d3", "d3"), "");
    }

    #[test]
    fn a_reload_still_clears_the_upper_half() {
        assert_eq!(after_store("w9", "w9"), "    mov w9, w9");
        assert_eq!(after_store("x9", "w9"), "    ldr w9, [sp, #8]");
    }
}
