// SPDX-License-Identifier: MPL-2.0
//! The VEX and EVEX instructions `lib/` writes by hand: unaligned vector moves
//! and lane additions on `ymm` (AVX2) and `zmm` (AVX-512) registers.

use crate::x86enc::{Inst, Mem, Opnd};

const PREFIX_66: u8 = 1;
const PREFIX_F3: u8 = 2;
const LOAD: u8 = 0x6F;
const STORE: u8 = 0x7F;
const ADD_QUADS: u8 = 0xD4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Width {
    Ymm,
    Zmm,
}

enum Rm {
    Register(u8),
    Memory(Mem),
}

/// One encoding: opcode in map `0F`, ModRM register, second source, ModRM rm.
struct Vector {
    width: Width,
    prefix: u8,
    opcode: u8,
    register: u8,
    /// 0 when the instruction has no second source.
    source: u8,
    rm: Rm,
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
    fn vex(&self, out: &mut Vec<u8>) {
        let (x, b) = self.extension_bits();
        let r = (self.register >> 3 & 1) ^ 1;
        let tail = (!self.source & 15) << 3 | 1 << 2 | self.prefix;
        if x == 0 && b == 0 {
            out.extend_from_slice(&[0xC5, r << 7 | tail]);
        } else {
            out.extend_from_slice(&[0xC4, r << 7 | (x ^ 1) << 6 | (b ^ 1) << 5 | 1, tail]);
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
            Width::Ymm => self.vex(&mut out),
            Width::Zmm => self.evex(wide_elements, &mut out),
        }
        out.push(self.opcode);
        self.modrm(&mut out)?;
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
    Some(rm.map(|rm| Vector { width, prefix: PREFIX_F3, opcode, register: register_number, source: 0, rm }))
}

/// `None` when `name` with these operands is none of these instructions.
pub(super) fn instruction(
    name: &str,
    ops: &[String],
    operand: &mut dyn FnMut(&str) -> Result<Opnd, String>,
) -> Option<Result<Inst, String>> {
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
        ("vpaddq", [a, b, c]) => {
            let ((width, to), (_, first), (_, second)) = (register(a)?, register(b)?, register(c)?);
            let rm = Rm::Register(second);
            let v = Vector { width, prefix: PREFIX_66, opcode: ADD_QUADS, register: to, source: first, rm };
            Some(v.encode(true))
        }
        _ => None,
    }
}
