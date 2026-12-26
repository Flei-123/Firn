// SPDX-License-Identifier: MPL-2.0
//! Privileged and system instructions of kernel code (inline `asm`). The bytes
//! are those of GNU `as` (`tests` in this file compare them).

use crate::x86enc::{Inst, Opnd, SseOp};

/// Instructions without operands.
const PLAIN: [(&str, &[u8]); 22] = [
    ("stac", &[0x0F, 0x01, 0xCB]),
    ("clac", &[0x0F, 0x01, 0xCA]),
    ("clts", &[0x0F, 0x06]),
    ("invd", &[0x0F, 0x08]),
    ("wbinvd", &[0x0F, 0x09]),
    ("wrmsr", &[0x0F, 0x30]),
    ("rdmsr", &[0x0F, 0x32]),
    ("xgetbv", &[0x0F, 0x01, 0xD0]),
    ("xsetbv", &[0x0F, 0x01, 0xD1]),
    ("monitor", &[0x0F, 0x01, 0xC8]),
    ("mwait", &[0x0F, 0x01, 0xC9]),
    ("swapgs", &[0x0F, 0x01, 0xF8]),
    ("rdtscp", &[0x0F, 0x01, 0xF9]),
    ("lfence", &[0x0F, 0xAE, 0xE8]),
    ("mfence", &[0x0F, 0xAE, 0xF0]),
    ("sfence", &[0x0F, 0xAE, 0xF8]),
    ("int3", &[0xCC]),
    ("sysretq", &[0x48, 0x0F, 0x07]),
    ("retfq", &[0x48, 0xCB]),
    ("lretq", &[0x48, 0xCB]),
    ("fninit", &[0xDB, 0xE3]),
    ("repe scasq", &[0xF3, 0x48, 0xAF]),
];

/// `0F <op> /digit` with one operand: (name, prefix, opcode, digit, REX.W).
const GROUPS: [(&str, u8, u8, u8, bool); 17] = [
    ("sldt", 0, 0x00, 0, false),
    ("str", 0, 0x00, 1, false),
    ("lldt", 0, 0x00, 2, false),
    ("ltr", 0, 0x00, 3, false),
    ("sgdt", 0, 0x01, 0, false),
    ("sidt", 0, 0x01, 1, false),
    ("lgdt", 0, 0x01, 2, false),
    ("lidt", 0, 0x01, 3, false),
    ("invlpg", 0, 0x01, 7, false),
    ("fxsave64", 0, 0xAE, 0, true),
    ("fxrstor64", 0, 0xAE, 1, true),
    ("ldmxcsr", 0, 0xAE, 2, false),
    ("stmxcsr", 0, 0xAE, 3, false),
    ("xsave64", 0, 0xAE, 4, true),
    ("xrstor64", 0, 0xAE, 5, true),
    ("xsaveopt64", 0, 0xAE, 6, true),
    ("clflush", 0, 0xAE, 7, false),
];

fn group(prefix: u8, op: u8, digit: u8, wide: bool, rm: Opnd) -> Inst {
    let op = SseOp { pfx: prefix, esc: 0, op, w: wide, digit: Some(digit) };
    Inst::Sse { op, reg: digit, rm, imm: None }
}

/// `cr3` -> `(false, 3)`, `dr7` -> `(true, 7)`.
fn special_register(name: &str) -> Option<(bool, u8)> {
    let (debug, digits) = match name.get(..2)? {
        "cr" => (false, &name[2..]),
        "dr" => (true, &name[2..]),
        _ => return None,
    };
    let n: u8 = digits.parse().ok()?;
    (n < 16).then_some((debug, n))
}

/// `mov` from or to a control or debug register.
fn special_move(ops: &[String], operand: &mut dyn FnMut(&str) -> Result<Opnd, String>) -> Option<Result<Inst, String>> {
    let [a, b] = ops else { return None };
    let (special, other, store) = match (special_register(a), special_register(b)) {
        (Some(s), None) => (s, b, true),
        (None, Some(s)) => (s, a, false),
        _ => return None,
    };
    let (debug, number) = special;
    let op = match (debug, store) {
        (false, false) => 0x20,
        (true, false) => 0x21,
        (false, true) => 0x22,
        (true, true) => 0x23,
    };
    let op = SseOp { pfx: 0, esc: 0, op, w: false, digit: None };
    Some(operand(other).map(|rm| Inst::Sse { op, reg: number, rm, imm: None }))
}

/// `bt`, `bts`, `btr`, `btc` with a constant bit number (`0F BA /digit ib`).
fn bit_test(
    name: &str,
    target: &str,
    bit: &str,
    operand: &mut dyn FnMut(&str) -> Result<Opnd, String>,
) -> Option<Result<Inst, String>> {
    let digit = 4 + ["bt", "bts", "btr", "btc"].iter().position(|n| *n == name)? as u8;
    let bit: u8 = bit.parse().ok()?;
    let wide = !target.starts_with("dword") && !target.starts_with('e');
    let op = SseOp { pfx: 0, esc: 0, op: 0xBA, w: wide, digit: Some(digit) };
    Some(operand(target).map(|rm| Inst::Sse { op, reg: digit, rm, imm: Some(bit) }))
}

const SEGMENTS: [&str; 6] = ["es", "cs", "ss", "ds", "fs", "gs"];

/// `mov` between a segment register and a general register (`8C` / `8E`).
fn segment_move(ops: &[String], operand: &mut dyn FnMut(&str) -> Result<Opnd, String>) -> Option<Result<Inst, String>> {
    let [a, b] = ops else { return None };
    let number = |s: &str| SEGMENTS.iter().position(|n| *n == s).map(|n| n as u8);
    let (segment, other, opcode) = match (number(a), number(b)) {
        (Some(s), None) => (s, b, 0x8E),
        (None, Some(s)) => (s, a, 0x8C),
        _ => return None,
    };
    let (register, bits) = match operand(other) {
        Ok(Opnd::Reg(register, bits)) => (register, bits),
        Ok(_) => return Some(Err("a segment register moves to or from a register".to_string())),
        Err(e) => return Some(Err(e)),
    };
    let mut bytes = Vec::with_capacity(4);
    // Loading a segment register reads 16 bits whatever the source says.
    if bits == 16 && opcode == 0x8C {
        bytes.push(0x66);
    }
    // `as` never sets REX.W here: the upper bits are cleared anyway.
    let rex = 0x40 | u8::from(register >= 8);
    if rex != 0x40 {
        bytes.push(rex);
    }
    bytes.extend_from_slice(&[opcode, 0xC0 | segment << 3 | (register & 7)]);
    Some(Ok(Inst::Raw(bytes)))
}

/// `None` when `name` is none of these instructions. `operand` parses one
/// operand with 64 bit as the default width.
pub(super) fn instruction(
    name: &str,
    ops: &[String],
    operand: &mut dyn FnMut(&str) -> Result<Opnd, String>,
) -> Option<Result<Inst, String>> {
    if name == "mov" {
        return segment_move(ops, operand).or_else(|| special_move(ops, operand));
    }
    if ops.is_empty() {
        let &(_, bytes) = PLAIN.iter().find(|(n, _)| *n == name)?;
        return Some(Ok(Inst::RepString(bytes)));
    }
    if let [target, bit] = ops {
        return bit_test(name, target, bit, operand);
    }
    let [only] = ops else { return None };
    if let Some(&(_, prefix, op, digit, wide)) = GROUPS.iter().find(|g| g.0 == name) {
        // `sldt ax` and `str ax` write 16 bits, `lldt ax` reads them without a prefix.
        let prefix = if (name == "sldt" || name == "str") && !only.ends_with(']') { 0x66 } else { prefix };
        return Some(operand(only).map(|rm| group(prefix, op, digit, wide, rm)));
    }
    let digit = match name {
        "rdrand" => 6,
        "rdseed" => 7,
        "clflushopt" => return Some(operand(only).map(|rm| group(0x66, 0xAE, 7, false, rm))),
        _ => return None,
    };
    Some(operand(only).map(|rm| group(0, 0xC7, digit, true, rm)))
}

#[cfg(test)]
mod tests {
    use crate::asm_x86::{assemble, SEC_TEXT};

    /// Every form the kernel and `lib/` write by hand.
    const SAMPLES: &str = include_str!("../../../tools/cache/cases/kernel_instructions.s");

    fn gnu_text(source: &str) -> Vec<u8> {
        let dir = std::env::temp_dir().join(format!("firn-asm-system-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (s, o, bin) = (dir.join("a.s"), dir.join("a.o"), dir.join("a.bin"));
        std::fs::write(&s, source).unwrap();
        let run = |cmd: &mut std::process::Command| assert!(cmd.status().unwrap().success());
        run(std::process::Command::new("as").arg("-o").arg(&o).arg(&s));
        run(std::process::Command::new("objcopy").args(["-O", "binary", "-j", ".text"]).arg(&o).arg(&bin));
        let bytes = std::fs::read(&bin).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        bytes
    }

    #[test]
    fn every_instruction_matches_gnu_as() {
        let head = ".intel_syntax noprefix\n.text\n";
        let lines: Vec<&str> = SAMPLES.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        let mut wrong = Vec::new();
        for line in &lines {
            let source = format!("{head}{line}\n");
            match assemble(&source) {
                Ok(a) if a.sections[SEC_TEXT].bytes == gnu_text(&source) => {}
                Ok(a) => wrong.push(format!("{line}: {:02x?} != {:02x?}", a.sections[SEC_TEXT].bytes, gnu_text(&source))),
                Err(e) => wrong.push(format!("{line}: {e}")),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
