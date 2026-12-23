// SPDX-License-Identifier: GPL-2.0-only
//! A comparison that repeats the one whose flags are still there: every `select` and every branch compares for
//! itself, and several of them often ask the same question.

const COMPARES: [&str; 4] = ["cmp", "cmn", "tst", "fcmp"];
/// Everything the emitter writes between two uses of one condition. Any other instruction ends the search.
const KEEP_FLAGS: [&str; 24] = [
    "mov", "movz", "movk", "movn", "fmov", "add", "sub", "mul", "madd", "msub", "and", "orr", "eor", "lsl", "lsr", "asr",
    "csel", "csinc", "cset", "ldr", "ldrb", "ldrh", "uxtb", "ubfx",
];

pub(super) fn drop_repeated_compares(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut valid: Option<&str> = None;
    for line in text.lines() {
        let position = line.starts_with("    .loc ");
        if !position && valid == Some(line) {
            continue;
        }
        if !position {
            valid = after(valid, line);
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The compare whose flags and operands still stand after `line`.
fn after<'a>(valid: Option<&'a str>, line: &'a str) -> Option<&'a str> {
    let (mnemonic, operands) = line.strip_prefix("    ")?.split_once(' ')?;
    if COMPARES.contains(&mnemonic) {
        return Some(line);
    }
    if !KEEP_FLAGS.contains(&mnemonic) {
        return None;
    }
    let compared = valid?.trim_start().split_once(' ')?.1;
    let written = if operands.contains("],") || operands.contains("]!") { operands } else { operands.split(',').next()? };
    let clash = registers(written).any(|w| registers(compared).any(|c| c == w));
    if clash { None } else { valid }
}

/// The registers named in an operand list, by number: `w3` and `x3` are the same one. A float and an integer
/// register of the same number count as equal, which only costs a dropped chance.
fn registers(operands: &str) -> impl Iterator<Item = &str> {
    operands
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.starts_with(|c| matches!(c, 'w' | 'x' | 's' | 'd' | 'q' | 'v')))
        .map(|t| &t[1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(lines: &[&str]) -> usize {
        drop_repeated_compares(&lines.iter().map(|l| format!("{}\n", l)).collect::<String>()).lines().count()
    }

    #[test]
    fn the_second_of_two_equal_compares_goes() {
        assert_eq!(kept(&["    cmp x8, #0", "    csel x1, x1, x17, eq", "    cmp x8, #0"]), 2);
        assert_eq!(kept(&["    fcmp d2, d3", "    .loc 1 2 3", "    fcmp d2, d3"]), 2);
    }

    #[test]
    fn a_change_in_between_keeps_it() {
        for middle in ["    mov w8, #1", "    adds x1, x1, #1", ".L3:", "    bl f", "    ldr x1, [x8], #8", "    cmp x9, #0"] {
            assert_eq!(kept(&["    cmp x8, #0", middle, "    cmp x8, #0"]), 3, "{}", middle);
        }
        // the 128-bit names of a float register
        for middle in ["    ldr q8, [x1]", "    mov v8.16b, v9.16b"] {
            assert_eq!(kept(&["    fcmp d8, d2", middle, "    fcmp d8, d2"]), 3, "{}", middle);
        }
    }
}
