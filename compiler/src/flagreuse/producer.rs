use crate::superopt::normalize::{parse_reg, split_line};

/// What the flags say after an instruction that wrote the compared register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Flags {
    /// `CF = OF = 0`: identical to those of `cmp reg, 0`.
    Exact,
    /// Only ZF and SF describe the result, CF and OF belong to the operation.
    ZeroSign,
}

pub(super) struct Producer {
    pub(super) flags: Flags,
    /// Flag-setting text that takes the place of a `lea` counter step.
    pub(super) rewritten: Option<String>,
}

const LOGIC: [&str; 3] = ["and", "or", "xor"];
const SUM: [&str; 2] = ["add", "sub"];
const SHIFT: [&str; 3] = ["shl", "shr", "sar"];

pub(super) fn producer(line: &str, reg: &str) -> Option<Producer> {
    let (mn, ops) = split_line(line)?;
    if ops.len() != 2 || ops[0] != reg {
        return None;
    }
    if mn == "lea" {
        let rewritten = Some(step_of(reg, ops[1])?);
        return Some(Producer { flags: Flags::ZeroSign, rewritten });
    }
    let flags = if LOGIC.contains(&mn) {
        Flags::Exact
    } else if SUM.contains(&mn) || (SHIFT.contains(&mn) && nonzero_count(ops[1])) {
        Flags::ZeroSign
    } else {
        return None;
    };
    Some(Producer { flags, rewritten: None })
}

// A shift by zero leaves the old flags; only a constant below the smallest
// operand width is known not to be masked to zero.
fn nonzero_count(op: &str) -> bool {
    matches!(op.parse::<u32>(), Ok(1..=7))
}

fn step_of(reg: &str, mem: &str) -> Option<String> {
    let (index, width) = parse_reg(reg)?;
    if width > 1 {
        return None;
    }
    let base = crate::superopt::normalize::GPR[index][0];
    let tail = mem.strip_prefix('[')?.strip_suffix(']')?.strip_prefix(base)?;
    let (op, digits) = match tail.as_bytes().first()? {
        b'+' => ("add", &tail[1..]),
        b'-' => ("sub", &tail[1..]),
        _ => return None,
    };
    let k: i64 = digits.parse().ok()?;
    (k > 0 && k <= i32::MAX as i64).then(|| format!("    {} {}, {}", op, reg, k))
}
