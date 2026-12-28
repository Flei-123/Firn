// SPDX-License-Identifier: MPL-2.0
//! The VEX and EVEX instructions on `ymm` (AVX2) and `zmm` (AVX-512) registers: what `lib/`
//! writes by hand and what the wide loops of the vectorizer need (`wide/`).

use crate::x86enc::{Inst, Mem, Opnd};

const NO_PREFIX: u8 = 0;
const PREFIX_66: u8 = 1;
const PREFIX_F3: u8 = 2;
const LOAD: u8 = 0x6F;
const STORE: u8 = 0x7F;
const ADD_QUADS: u8 = 0xD4;

const MAP_0F: u8 = 1;
const MAP_0F38: u8 = 2;
const MAP_0F3A: u8 = 3;

/// `op to, first, second/m256`: name, mandatory prefix, opcode.
const LANEWISE: [(&str, u8, u8); 19] = [
    ("vpaddb", PREFIX_66, 0xFC),
    ("vpaddd", PREFIX_66, 0xFE),
    ("vpaddq", PREFIX_66, ADD_QUADS),
    ("vpsubd", PREFIX_66, 0xFA),
    ("vpsubq", PREFIX_66, 0xFB),
    ("vpand", PREFIX_66, 0xDB),
    ("vpandn", PREFIX_66, 0xDF),
    ("vpor", PREFIX_66, 0xEB),
    ("vpxor", PREFIX_66, 0xEF),
    ("vaddps", NO_PREFIX, 0x58),
    ("vmulps", NO_PREFIX, 0x59),
    ("vsubps", NO_PREFIX, 0x5C),
    ("vdivps", NO_PREFIX, 0x5E),
    ("vaddpd", PREFIX_66, 0x58),
    ("vmulpd", PREFIX_66, 0x59),
    ("vsubpd", PREFIX_66, 0x5C),
    ("vdivpd", PREFIX_66, 0x5E),
    ("vpcmpgtd", PREFIX_66, 0x66),
    ("vpmulld", PREFIX_66, 0x40),
];

/// `op to, from, imm8`: name, opcode, the digit in the ModRM register field.
const SHIFTS: [(&str, u8, u8); 4] =
    [("vpslld", 0x72, 6), ("vpsrld", 0x72, 2), ("vpsllq", 0x73, 6), ("vpsrlq", 0x73, 2)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Width {
    Xmm,
    Ymm,
    Zmm,
}

enum Rm {
    Register(u8),
    Memory(Mem),
}

/// One encoding: opcode in its map, ModRM register, second source, ModRM rm.
struct Vector {
    width: Width,
    map: u8,
    prefix: u8,
    opcode: u8,
    register: u8,
    /// 0 when the instruction has no second source.
    source: u8,
    rm: Rm,
    immediate: Option<u8>,
}

fn register(name: &str) -> Option<(Width, u8)> {
    let (width, limit, digits) = match name.get(..3)? {
        "ymm" => (Width::Ymm, 16, &name[3..]),
        "zmm" => (Width::Zmm, 32, &name[3..]),
        _ => return None,
    };
    let n: u8 = digits.parse().ok()?;
    (n < limit).then_some((width, n))
}

impl Vector {
    fn extension_bits(&self) -> (u8, u8) {
        match &self.rm {
            // For a register operand the X bit is bit 4 of its number.
            Rm::Register(r) => (r >> 4 & 1, r >> 3 & 1),
            Rm::Memory(m) => (m.index.map_or(0, |i| i >> 3), m.base.map_or(0, |b| b >> 3)),
        }
    }

    /// VEX, in the two byte form when it can say everything (as `as` does).
    fn vex(&self, wide: bool, out: &mut Vec<u8>) {
        let (x, b) = self.extension_bits();
        let r = (self.register >> 3 & 1) ^ 1;
        let long = u8::from(self.width != Width::Xmm);
        let tail = (!self.source & 15) << 3 | long << 2 | self.prefix;
        if x == 0 && b == 0 && self.map == MAP_0F && !wide {
            out.extend_from_slice(&[0xC5, r << 7 | tail]);
        } else {
            let first = r << 7 | (x ^ 1) << 6 | (b ^ 1) << 5 | self.map;
            out.extend_from_slice(&[0xC4, first, u8::from(wide) << 7 | tail]);
        }
    }

    fn evex(&self, wide: bool, out: &mut Vec<u8>) {
        let (x, b) = self.extension_bits();
        let r = (self.register >> 3 & 1) ^ 1;
        let r_high = (self.register >> 4 & 1) ^ 1;
        let first = r << 7 | (x ^ 1) << 6 | (b ^ 1) << 5 | r_high << 4 | 1;
        let second = u8::from(wide) << 7 | (!self.source & 15) << 3 | 1 << 2 | self.prefix;
        // 0x40: 512 bit; bit 3 is the inverted fifth bit of the second source.
        let third = 0x40 | ((self.source >> 4 & 1) ^ 1) << 3;
        out.extend_from_slice(&[0x62, first, second, third]);
    }

    fn modrm(&self, out: &mut Vec<u8>) -> Result<(), String> {
        let reg = (self.register & 7) << 3;
        let m = match &self.rm {
            Rm::Register(r) => {
                out.push(0xC0 | reg | (r & 7));
                return Ok(());
            }
            Rm::Memory(m) => m,
        };
        let Some(base) = m.base.filter(|_| !m.rip && m.disp_fix.is_none()) else {
            return Err("a vector operand needs a base register".to_string());
        };
        // EVEX counts an 8 bit displacement in whole vectors.
        let unit = if self.width == Width::Zmm { 64 } else { 1 };
        let short = i8::try_from(m.disp / unit).ok().filter(|_| m.disp % unit == 0);
        let mode: u8 = match short {
            _ if m.disp == 0 && base & 7 != 5 => 0,
            Some(_) => 1,
            None => 2,
        };
        let needs_sib = m.index.is_some() || base & 7 == 4;
        out.push(mode << 6 | reg | if needs_sib { 4 } else { base & 7 });
        if needs_sib {
            let scale = m.scale.max(1).trailing_zeros() as u8;
            out.push(scale << 6 | (m.index.map_or(4, |i| i & 7)) << 3 | (base & 7));
        }
        match (mode, short) {
            (1, Some(d)) => out.push(d as u8),
            (2, _) => out.extend_from_slice(&(m.disp as i32).to_le_bytes()),
            _ => {}
        }
        Ok(())
    }

    fn encode(&self, wide_elements: bool) -> Result<Inst, String> {
        let mut out = Vec::with_capacity(11);
        if let Rm::Memory(m) = &self.rm {
            if m.seg != 0 {
                out.push(m.seg);
            }
        }
        match self.width {
            // The W bit of these is only set for a 64-bit general purpose operand.
            Width::Xmm => self.vex(wide_elements, &mut out),
            Width::Ymm => self.vex(false, &mut out),
            Width::Zmm => self.evex(wide_elements, &mut out),
        }
        out.push(self.opcode);
        self.modrm(&mut out)?;
        out.extend(self.immediate);
        Ok(Inst::Raw(out))
    }
}

fn memory(text: &str, operand: &mut dyn FnMut(&str) -> Result<Opnd, String>) -> Result<Mem, String> {
    match operand(text)? {
        Opnd::Mem(m) => Ok(m),
        _ => Err(format!("'{text}' is neither a vector register nor memory")),
    }
}

/// `vmovdqu` / `vmovdqu64`: register from memory or register, or into memory.
fn vector_move(a: &str, b: &str, operand: &mut dyn FnMut(&str) -> Result<Opnd, String>) -> Option<Result<Vector, String>> {
    let (width, opcode, register_number, other) = match (register(a), register(b)) {
        (Some((width, n)), _) => (width, LOAD, n, b),
        (None, Some((width, n))) => (width, STORE, n, a),
        _ => return None,
    };
    let rm = match register(other) {
        Some((_, n)) => Ok(Rm::Register(n)),
        None => memory(other, operand).map(Rm::Memory),
    };
    Some(rm.map(|rm| Vector { prefix: PREFIX_F3, ..plain(width, opcode, register_number, rm) }))
}

/// A `66 0F` instruction with two operands; the callers change what is different.
fn plain(width: Width, opcode: u8, register: u8, rm: Rm) -> Vector {
    Vector { width, map: MAP_0F, prefix: PREFIX_66, opcode, register, source: 0, rm, immediate: None }
}

fn number(text: &str, limit: u8) -> Result<u8, String> {
    match text.parse::<u8>() {
        Ok(n) if n < limit => Ok(n),
        _ => Err(format!("'{text}' is not a number below {limit}")),
    }
}

fn lanewise(
    name: &str,
    [a, b, c]: [&str; 3],
    operand: &mut dyn FnMut(&str) -> Result<Opnd, String>,
) -> Option<Result<Inst, String>> {
    let &(_, prefix, opcode) = LANEWISE.iter().find(|entry| entry.0 == name)?;
    let ((width, to), (_, first)) = (register(a)?, register(b)?);
    // Of the table only this addition is written with `zmm` registers.
    if width == Width::Zmm && opcode != ADD_QUADS {
        return Some(Err(format!("{name} is not available on this register")));
    }
    let map = if name == "vpmulld" { MAP_0F38 } else { MAP_0F };
    let rm = match register(c) {
        Some((_, n)) => Ok(Rm::Register(n)),
        None => memory(c, operand).map(Rm::Memory),
    };
    Some(rm.and_then(|rm| Vector { map, prefix, source: first, ..plain(width, opcode, to, rm) }.encode(true)))
}

fn shift(name: &str, [a, b, c]: [&str; 3]) -> Option<Result<Inst, String>> {
    let &(_, opcode, digit) = SHIFTS.iter().find(|entry| entry.0 == name)?;
    let ((width, to), (_, from)) = (register(a)?, register(b)?);
    let shifted = |n| Vector { source: to, immediate: Some(n), ..plain(width, opcode, digit, Rm::Register(from)) };
    Some(number(c, 64).and_then(|n| shifted(n).encode(true)))
}

fn narrow(name: &str) -> Option<u8> {
    crate::x86enc::xmm_by_name(name)
}

fn general(text: &str, operand: &mut dyn FnMut(&str) -> Result<Opnd, String>) -> Option<u8> {
    match operand(text) {
        Ok(Opnd::Reg(r, _)) => Some(r),
        _ => None,
    }
}

/// The instructions between a `ymm` register and an `xmm` or general purpose one.
fn between_widths(
    name: &str,
    ops: &[String],
    operand: &mut dyn FnMut(&str) -> Result<Opnd, String>,
) -> Option<Result<Inst, String>> {
    let v = match (name, ops) {
        ("vpbroadcastq", [a, b]) => {
            let ((width, to), from) = (register(a)?, narrow(b)?);
            Vector { map: MAP_0F38, ..plain(width, 0x59, to, Rm::Register(from)) }
        }
        ("vextracti128", [a, b, half]) => {
            let (to, (width, from)) = (narrow(a)?, register(b)?);
            let half = match number(half, 2) {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            };
            Vector { map: MAP_0F3A, immediate: Some(half), ..plain(width, 0x39, from, Rm::Register(to)) }
        }
        ("vinserti128", [a, b, c, half]) => {
            let ((width, to), (_, low), high) = (register(a)?, register(b)?, narrow(c)?);
            let half = match number(half, 2) {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            };
            let rm = Rm::Register(high);
            Vector { map: MAP_0F3A, source: low, immediate: Some(half), ..plain(width, 0x38, to, rm) }
        }
        ("vmovq", [a, b]) => plain(Width::Xmm, 0x6E, narrow(a)?, Rm::Register(general(b, operand)?)),
        ("vmovmskps" | "vmovmskpd", [a, b]) => {
            let (to, (width, from)) = (general(a, operand)?, register(b)?);
            let prefix = if name == "vmovmskps" { NO_PREFIX } else { PREFIX_66 };
            Vector { prefix, ..plain(width, 0x50, to, Rm::Register(from)) }
        }
        _ => return None,
    };
    Some(v.encode(true))
}

/// `None` when `name` with these operands is none of these instructions.
pub(super) fn instruction(
    name: &str,
    ops: &[String],
    operand: &mut dyn FnMut(&str) -> Result<Opnd, String>,
) -> Option<Result<Inst, String>> {
    if !name.starts_with('v') {
        return None;
    }
    match (name, ops) {
        // `vmovdqu` has no AVX-512 form, `vmovdqu64` is only written for one.
        ("vmovdqu" | "vmovdqu64", [a, b]) => {
            let found = vector_move(a, b, operand)?;
            Some(found.and_then(|v| {
                if (v.width == Width::Zmm) != (name == "vmovdqu64") {
                    return Err(format!("{name} does not take this register"));
                }
                v.encode(true)
            }))
        }
        ("vzeroupper", []) => Some(Ok(Inst::Raw(vec![0xC5, 0xF8, 0x77]))),
        (_, [a, b, c]) => lanewise(name, [a, b, c], operand)
            .or_else(|| shift(name, [a, b, c]))
            .or_else(|| between_widths(name, ops, operand)),
        _ => between_widths(name, ops, operand),
    }
}
