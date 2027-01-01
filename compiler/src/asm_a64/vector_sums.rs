// SPDX-License-Identifier: MPL-2.0
//! Encodings for the instructions of `simd_a64/sums.rs`.

use super::*;

impl Asm {
    /// `Ok(None)` when `m` is not one of these; the base words are checked against GNU `as`.
    pub(super) fn try_vector_sums(&mut self, m: &str, ops: &[String]) -> Result<Option<()>, String> {
        let regs: Vec<VecOp> = ops.iter().filter_map(|o| parse_vec(o)).collect();
        if regs.len() != ops.len() || regs.len() < 2 {
            return Ok(None);
        }
        let size = |v: &VecOp| match v.elem {
            'b' => 0u32,
            'h' => 1,
            's' => 2,
            _ => 3,
        };
        let full = |v: &VecOp| u32::from(v.count * elem_bits(v.elem) == 128);
        let (a, b) = (&regs[0], &regs[1]);
        let word = match (m, regs.len()) {
            ("uaddlp", 2) => 0x2E20_2800 | (full(b) << 30) | (size(b) << 22),
            // `uxtl`/`sxtl` are `ushll`/`sshll` by 0; immh names the source width.
            ("uxtl" | "uxtl2" | "sxtl" | "sxtl2", 2) => {
                let unsigned = u32::from(m.starts_with('u'));
                let upper = u32::from(m.ends_with('2'));
                0x0F00_A400 | (upper << 30) | (unsigned << 29) | (elem_bits(b.elem) << 16)
            }
            (_, 3) => {
                let c = &regs[2];
                let base = match m {
                    "uabd" => 0x2E20_7400,
                    "sqadd" => 0x0E20_0C00,
                    "mul" => 0x0E20_9C00,
                    "addp" => 0x0E20_BC00,
                    "smull" | "smull2" => 0x0E20_C000,
                    _ => return Ok(None),
                };
                base | (full(b) << 30) | (size(b) << 22) | rm(c.reg)
            }
            _ => return Ok(None),
        };
        self.word(word | rn(b.reg) | rd(a.reg));
        Ok(Some(()))
    }
}
