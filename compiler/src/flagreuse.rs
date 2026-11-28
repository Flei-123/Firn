// SPDX-License-Identifier: MPL-2.0

const MAX_BETWEEN: usize = 2;
const REGS: [&str; 16] = [
    "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "rbp", "rsp", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15",
];

fn real(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with(".loc ")
}

fn is_label(line: &str) -> bool {
    let t = line.trim();
    t.ends_with(':') && !t.contains(' ')
}

fn step_of(line: &str) -> Option<(&str, i64)> {
    let rest = line.trim().strip_prefix("lea ")?;
    let (dst, mem) = rest.split_once(", ")?;
    let inner = mem.strip_prefix('[')?.strip_suffix(']')?;
    let tail = inner.strip_prefix(dst)?;
    let (sign, digits) = match tail.as_bytes().first()? {
        b'+' => (1i64, &tail[1..]),
        b'-' => (-1i64, &tail[1..]),
        _ => return None,
    };
    let k: i64 = digits.parse().ok()?;
    (REGS.contains(&dst) && k > 0 && k <= i32::MAX as i64).then_some((dst, sign * k))
}

fn neutral(line: &str, reg: &str) -> bool {
    let t = line.trim();
    let Some(rest) = t.strip_prefix("lea ").or_else(|| t.strip_prefix("mov ")) else { return false };
    let Some((dst, _)) = rest.split_once(", ") else { return false };
    let memory = dst.contains('[');
    (memory || REGS.contains(&dst)) && dst != reg
}

fn sign_jump(line: &str) -> Option<(&'static str, &str)> {
    let t = line.trim();
    if let Some(l) = t.strip_prefix("jl ") {
        return Some(("js", l));
    }
    t.strip_prefix("jge ").map(|l| ("jns", l))
}

fn next_real(lines: &[&str], from: usize) -> Option<usize> {
    (from..lines.len()).find(|&j| real(lines[j]))
}

fn fold_at(lines: &[&str], i: usize) -> Option<(usize, usize, String, String)> {
    let (reg, step) = step_of(lines[i])?;
    let mut j = next_real(lines, i + 1)?;
    let mut between = 0;
    while neutral(lines[j], reg) {
        between += 1;
        if between > MAX_BETWEEN || is_label(lines[j]) {
            return None;
        }
        j = next_real(lines, j + 1)?;
    }
    if lines[j].trim() != format!("cmp {}, 0", reg) {
        return None;
    }
    let jcc_at = next_real(lines, j + 1)?;
    let (jump, target) = sign_jump(lines[jcc_at])?;
    let op = if step < 0 { "sub" } else { "add" };
    Some((j, jcc_at, format!("    {} {}, {}", op, reg, step.abs()), format!("    {} {}", jump, target)))
}

pub fn run(asm: &str) -> String {
    if std::env::var_os("FIRN_NO_FLAGREUSE").is_some() || !asm.contains("\n    cmp ") {
        return asm.to_string();
    }
    let lines: Vec<&str> = asm.lines().collect();
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let mut drop: Vec<bool> = vec![false; lines.len()];
    for i in 0..lines.len() {
        if let Some((cmp_at, jcc_at, step, jump)) = fold_at(&lines, i) {
            out[i] = step;
            out[jcc_at] = jump;
            drop[cmp_at] = true;
        }
    }
    let mut res = String::with_capacity(asm.len());
    for (line, gone) in out.iter().zip(&drop) {
        if !gone {
            res.push_str(line);
            res.push('\n');
        }
    }
    if !asm.ends_with('\n') {
        res.pop();
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lea_cmp_jl_becomes_sub_js() {
        let asm = "f:\n    lea rsi, [rsi-1]\n    lea rbx, [r9+rsi*8]\n    cmp rsi, 0\n    jl .Lcold\n    ret\n";
        let out = run(asm);
        assert_eq!(out, "f:\n    sub rsi, 1\n    lea rbx, [r9+rsi*8]\n    js .Lcold\n    ret\n");
    }

    #[test]
    fn jge_becomes_jns() {
        let out = run("f:\n    lea r8, [r8+4]\n    cmp r8, 0\n    jge .L1\n");
        assert_eq!(out, "f:\n    add r8, 4\n    jns .L1\n");
    }

    #[test]
    fn write_of_the_register_in_between_blocks_the_fold() {
        let asm = "f:\n    lea rsi, [rsi-1]\n    mov rsi, rdi\n    cmp rsi, 0\n    jl .L1\n";
        assert_eq!(run(asm), asm);
    }

    #[test]
    fn label_in_between_blocks_the_fold() {
        let asm = "f:\n    lea rsi, [rsi-1]\n.L2:\n    cmp rsi, 0\n    jl .L1\n";
        assert_eq!(run(asm), asm);
    }

    #[test]
    fn other_jump_condition_is_left_alone() {
        let asm = "f:\n    lea rsi, [rsi-1]\n    cmp rsi, 0\n    jle .L1\n";
        assert_eq!(run(asm), asm);
    }
}
