// SPDX-License-Identifier: MPL-2.0

mod producer;
#[cfg(test)]
mod tests;

use crate::superopt::liveness::{flags_dead_after, keeps_flags, label_map, Labels};
use crate::superopt::normalize::{parse_reg, split_line};
use producer::{producer, Flags, Producer};

const MAX_BETWEEN: usize = 8;

struct Fold {
    step: Option<(usize, String)>,
    compare: usize,
    jump: (usize, String),
}

fn real(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with(".loc ")
}

fn compared_to_zero(line: &str) -> Option<&str> {
    let reg = line.trim().strip_prefix("cmp ")?.strip_suffix(", 0")?;
    parse_reg(reg).map(|_| reg)
}

fn writes(ops: &[&str], reg: &str) -> bool {
    match (ops.first().and_then(|o| parse_reg(o)), parse_reg(reg)) {
        (Some((a, _)), Some((b, _))) => a == b,
        _ => false,
    }
}

/// The instruction whose result `reg` is at `compare`, if nothing in between
/// touches the register or the flags.
fn find_producer(lines: &[&str], compare: usize, reg: &str) -> Option<(usize, Producer)> {
    let mut jumped = false;
    let before = (0..compare).rev().filter(|&i| real(lines[i])).take(MAX_BETWEEN);
    for i in before {
        if let Some(p) = producer(lines[i], reg) {
            // The jump in between read the flags from before the `lea`.
            return (!jumped || p.rewritten.is_none()).then_some((i, p));
        }
        let (mn, ops) = split_line(lines[i])?;
        if mn != "jmp" && mn.starts_with('j') {
            jumped = true;
        } else if !keeps_flags(mn) || writes(&ops, reg) {
            return None;
        }
    }
    None
}

fn jump_on(flags: Flags, mn: &str) -> Option<&str> {
    if flags == Flags::Exact {
        return Some(mn);
    }
    Some(match mn {
        "je" | "jbe" => "je",
        "jne" | "ja" => "jne",
        "jl" | "js" => "js",
        "jge" | "jns" => "jns",
        _ => return None,
    })
}

fn fold_at(lines: &[&str], labels: &Labels, compare: usize) -> Option<Fold> {
    let reg = compared_to_zero(lines[compare])?;
    let jump_at = (compare + 1..lines.len()).find(|&j| real(lines[j]))?;
    let (mn, ops) = split_line(lines[jump_at])?;
    if !mn.starts_with('j') || mn == "jmp" || ops.len() != 1 {
        return None;
    }
    let (at, p) = find_producer(lines, compare, reg)?;
    let jump = jump_on(p.flags, mn)?;
    let target = *labels.get(ops[0])?;
    let dead = |from| flags_dead_after(lines, from, labels);
    if p.flags != Flags::Exact && !(dead(jump_at + 1) && dead(target)) {
        return None;
    }
    let jump = (jump_at, format!("    {} {}", jump, ops[0]));
    Some(Fold { step: p.rewritten.map(|text| (at, text)), compare, jump })
}

pub fn run(asm: &str) -> String {
    if std::env::var_os("FIRN_NO_FLAGREUSE").is_some() || !asm.contains(", 0\n") {
        return asm.to_string();
    }
    let lines: Vec<&str> = asm.lines().collect();
    let labels = label_map(&lines);
    let mut out: Vec<Option<String>> = lines.iter().map(|l| Some(l.to_string())).collect();
    for i in 0..lines.len() {
        let Some(fold) = fold_at(&lines, &labels, i) else { continue };
        if let Some((at, text)) = fold.step {
            out[at] = Some(text);
        }
        out[fold.compare] = None;
        out[fold.jump.0] = Some(fold.jump.1);
    }
    let mut text = out.into_iter().flatten().collect::<Vec<_>>().join("\n");
    if asm.ends_with('\n') {
        text.push('\n');
    }
    text
}
