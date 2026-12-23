// SPDX-License-Identifier: MPL-2.0
//! Division by constants via magic numbers.

use super::*;

/// ROUND SPEED -- the magic number for an UNSIGNED division by `d`.
///
/// Hacker's Delight figure 10-3, written for `n` bits instead of 32.
/// Yields `(m, add, s)`, to be used as
///
/// ```text
///   q = mulhi(x, m) >> s                       (add == false)
///   q = (((x - mulhi(x, m)) >> 1) + mulhi) >> (s - 1)   (add == true)
/// ```
///
/// The `add` case exists because the exact magic number needs `n + 1` bits
/// for some divisors; `m` is then the low `n` bits of it and the fixup adds
/// the missing power of two back without ever overflowing.
///
/// Checked against Python's integer division for both widths over every
/// divisor from 2 to 300 plus the edges, and for `d = 251` at 64 bits it
/// yields 367465021388636487 -- the same constant `rustc` puts into
/// `bench/rust/bytecount.rs`.
pub(super) fn magic_u(d: u128, n: u32) -> (u128, bool, u32) {
    debug_assert!(n >= 8 && n <= 64 && d >= 2 && d < (1u128 << n));
    let mask: u128 = (1u128 << n) - 1;
    let half: u128 = 1u128 << (n - 1);
    let mut a = false;
    let neg_d = ((1u128 << n) - d) & mask;
    let nc = mask - (neg_d % d);
    let mut p = n - 1;
    let two_p = 1u128 << p;
    let mut q1 = two_p / nc;
    let mut r1 = two_p - q1 * nc;
    let mut q2 = (two_p - 1) / d;
    let mut r2 = (two_p - 1) - q2 * d;
    loop {
        p += 1;
        if r1 >= nc - r1 {
            q1 = 2 * q1 + 1;
            r1 = 2 * r1 - nc;
        } else {
            q1 *= 2;
            r1 *= 2;
        }
        if r2 + 1 >= d - r2 {
            if q2 >= half - 1 {
                a = true;
            }
            q2 = 2 * q2 + 1;
            r2 = 2 * r2 + 1 - d;
        } else {
            if q2 >= half {
                a = true;
            }
            q2 *= 2;
            r2 = 2 * r2 + 1;
        }
        let delta = d - 1 - r2;
        if !(p < 2 * n && (q1 < delta || (q1 == delta && r1 == 0))) {
            break;
        }
    }
    ((q2 + 1) & mask, a, p - n)
}

/// ROUND SPEED -- the magic number for a SIGNED division by `d`
/// (Hacker's Delight figure 10-1, generalised to `n` bits). Yields
/// `(m, s)`; `m` is the two's complement bit pattern of an `n` bit signed
/// number. Requires `|d| >= 2` and `|d| < 2^(n-1)`.
pub(super) fn magic_s(d: i128, n: u32) -> (u128, u32) {
    debug_assert!(n >= 8 && n <= 64);
    let mask: u128 = (1u128 << n) - 1;
    let two: i128 = 1i128 << (n - 1);
    let ad: i128 = d.abs();
    let t: i128 = two + i128::from(d < 0);
    let anc = t - 1 - t % ad;
    let mut p = n - 1;
    let mut q1 = two / anc;
    let mut r1 = two - q1 * anc;
    let mut q2 = two / ad;
    let mut r2 = two - q2 * ad;
    loop {
        p += 1;
        q1 *= 2;
        r1 *= 2;
        if r1 >= anc {
            q1 += 1;
            r1 -= anc;
        }
        q2 *= 2;
        r2 *= 2;
        if r2 >= ad {
            q2 += 1;
            r2 -= ad;
        }
        let delta = ad - r2;
        if !(q1 < delta || (q1 == delta && r1 == 0)) {
            break;
        }
    }
    let m = if d < 0 { -(q2 + 1) } else { q2 + 1 };
    ((m as u128) & mask, p - n)
}

/// `n` bit two's complement read as a signed number.
pub(super) fn as_signed(v: u128, n: u32) -> i128 {
    let m = 1u128 << (n - 1);
    if v & m != 0 {
        (v as i128) - (1i128 << n)
    } else {
        v as i128
    }
}

/// The registers `inst_clobbers` reserves for a division.
const SCRATCH: [&str; 3] = ["rax", "rcx", "rdx"];

/// One division by a constant: `d = a / k` or `d = a % k` in `bits` (32 or 64) wide registers.
struct DivConst<'a, 'b> {
    ra: &'a Ra<'b>,
    ty: FTy,
    bits: u32,
    rem: bool,
    a: Val,
    d: Val,
}

/// ROUND SPEED -- `a / k` and `a % k` for a CONSTANT `k`, without `div`.
///
/// `div r64` costs some 14 to 47 cycles on this processor and blocks the
/// divider while it runs; a multiplication costs three. `bench/firn/
/// bytecount.fi` fills its 16 MiB buffer with `i % 251` -- 16.7 million
/// divisions in one loop, and `rustc` does not emit a single `div` for it.
///
/// Yields `false` when this path does not apply; the caller then emits the
/// `div` it always did. Refused: `k == 0` (the program is supposed to trap),
/// `k == 1` / `k == -1` (nothing to compute, and `-1` is the `MIN / -1`
/// special case) and anything wider than 64 bits.
///
/// Registers: `rax`, `rcx` and `rdx` only, exactly like the `div` path, so
/// `inst_clobbers` (which says `M_RDX` for both `Bin(Div|Rem)` and
/// `CheckedDiv`) stays right. The target register is written last: it may be
/// the register of the dividend.
pub(super) fn emit_div_const(e: &mut Emitter, ra: &Ra, op: BinOp, ty: FTy, a: Val, k: i64, d: Val) -> bool {
    if ty.is_float() || ty.bits() > 64 {
        return false;
    }
    let bits = if ty.bits() > 32 { 64 } else { 32 };
    let div = DivConst { ra, ty, bits, rem: op == BinOp::Rem, a, d };
    if !ty.signed() {
        let k = u128::from(k as u64) & ((1u128 << bits) - 1);
        if k < 2 {
            return false;
        }
        div.unsigned(e, k);
        return true;
    }
    let k = i128::from(k);
    if k == 0 || k == 1 || k == -1 || k.abs() >= (1i128 << (bits - 1)) {
        return false;
    }
    // Up to 2^30 the mask fits an imm32.
    if k > 1 && (k & (k - 1)) == 0 && k <= (1i128 << 30) {
        div.signed_power_of_two(e, k as i64);
    } else {
        div.signed(e, k);
    }
    true
}

impl DivConst<'_, '_> {
    fn reg(&self, r: &str) -> String {
        rn(r, self.bits)
    }

    /// The register that holds the dividend in full width until the target is written: its own
    /// one, unless the computation overwrites that; otherwise a copy in `rcx`.
    fn dividend(&self, e: &mut Emitter) -> &'static str {
        if let (None, Loc::Reg(r)) = (self.ra.a.imm(self.a), self.ra.a.place(self.a)) {
            if self.ty.bits() == self.bits && !SCRATCH.contains(&r) {
                return r;
            }
        }
        self.ra.load_ext(e, "rcx", self.a, self.ty, self.bits);
        "rcx"
    }

    /// `d = x - y`, with `y` in `rax` or `rdx`.
    fn store_difference(&self, e: &mut Emitter, x: &str, y: &str) {
        let work = match self.ra.a.loc(self.d) {
            Loc::Reg(r) if r != y => r,
            _ => "rcx",
        };
        if work != x {
            e.line(&format!("mov {}, {}", self.reg(work), self.reg(x)));
        }
        e.line(&format!("sub {}, {}", self.reg(work), self.reg(y)));
        self.ra.store_dst(e, self.d, work);
    }

    /// `d = q`, or for a remainder `d = x - q * k`.
    fn finish(&self, e: &mut Emitter, x: &str, q: &str, k: i64) {
        if self.rem {
            e.line(&format!("imul {}, {}, {}", self.reg(q), self.reg(q), k));
            self.store_difference(e, x, q);
        } else {
            self.ra.store_dst(e, self.d, q);
        }
    }

    /// Signed division by 2^L: no multiplication.
    /// q = (x + ((x >> (bits-1)) >>> (bits-L))) >> L  rounds towards zero like `idiv`;
    /// x % 2^L = x - (q << L) = x - ((x + bias) & -2^L).
    fn signed_power_of_two(&self, e: &mut Emitter, k: i64) {
        let (l, bits, rax) = (k.trailing_zeros(), self.bits, self.reg("rax"));
        let x = self.dividend(e);
        e.line(&format!("mov {}, {}", rax, self.reg(x)));
        // the sign mask shifted right is just the sign bit when L == 1
        if l > 1 {
            e.line(&format!("sar {}, {}", rax, bits - 1));
        }
        e.line(&format!("shr {}, {}", rax, bits - l));
        e.line(&format!("add {}, {}", rax, self.reg(x)));
        if self.rem {
            e.line(&format!("and {}, {}", rax, -k));
            self.store_difference(e, x, "rax");
        } else {
            e.line(&format!("sar {}, {}", rax, l));
            self.ra.store_dst(e, self.d, "rax");
        }
    }

    fn signed(&self, e: &mut Emitter, k: i128) {
        let (rax, rdx) = (self.reg("rax"), self.reg("rdx"));
        let (m, sh) = magic_s(k, self.bits);
        let ms = as_signed(m, self.bits);
        let x = self.dividend(e);
        e.line(&format!("mov {}, {}", rax, m));
        e.line(&format!("imul {}", self.reg(x)));
        if k > 0 && ms < 0 {
            e.line(&format!("add {}, {}", rdx, self.reg(x)));
        } else if k < 0 && ms > 0 {
            e.line(&format!("sub {}, {}", rdx, self.reg(x)));
        }
        if sh > 0 {
            e.line(&format!("sar {}, {}", rdx, sh));
        }
        // + 1 if the quotient came out negative (round towards zero)
        e.line(&format!("mov {}, {}", rax, rdx));
        e.line(&format!("shr {}, {}", rax, self.bits - 1));
        e.line(&format!("add {}, {}", rdx, rax));
        self.finish(e, x, "rdx", k as i64);
    }

    fn unsigned(&self, e: &mut Emitter, k: u128) {
        let (m, add, sh) = magic_u(k, self.bits);
        let x = self.dividend(e);
        e.line(&format!("mov {}, {}", self.reg("rax"), m));
        e.line(&format!("mul {}", self.reg(x)));
        let q = if add {
            // The fixup destroys its operand; only a quotient can spare the copy of the dividend.
            let q = if x == "rcx" && !self.rem { "rcx" } else { "rax" };
            if q != x {
                e.line(&format!("mov {}, {}", self.reg(q), self.reg(x)));
            }
            e.line(&format!("sub {}, {}", self.reg(q), self.reg("rdx")));
            e.line(&format!("shr {}, 1", self.reg(q)));
            e.line(&format!("add {}, {}", self.reg(q), self.reg("rdx")));
            if sh > 1 {
                e.line(&format!("shr {}, {}", self.reg(q), sh - 1));
            }
            q
        } else {
            if sh > 0 {
                e.line(&format!("shr {}, {}", self.reg("rdx"), sh));
            }
            "rdx"
        };
        // An imm32 is sign-extended: a 32-bit divisor is written as its bit pattern.
        let imm = if self.bits == 32 { i64::from(k as u32 as i32) } else { k as i64 };
        self.finish(e, x, q, imm);
    }
}
