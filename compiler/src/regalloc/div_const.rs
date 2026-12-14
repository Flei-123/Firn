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
/// `CheckedDiv`) stays right. The dividend is fetched into `rcx` ONCE, at
/// the top, and `mul`/`imul` leave `rcx` alone -- so nothing is ever read
/// from its home again after `rdx` has been overwritten.
pub(super) fn emit_div_const(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    k: i64,
    d: Val,
) -> bool {
    if ty.is_float() || ty.bits() > 64 {
        return false;
    }
    let bits = if ty.bits() > 32 { 64 } else { 32 };
    let rem = op == BinOp::Rem;
    let ra_w = |r: &str| rn(r, bits);
    if ty.signed() {
        let k = k as i128;
        if k == 0 || k == 1 || k == -1 || k.abs() >= (1i128 << (bits - 1)) {
            return false;
        }
        // Signed division by 2^L (L <= 30, so the mask fits an imm32): no multiplication.
        // q = (x + ((x >> (bits-1)) >>> (bits-L))) >> L  rounds towards zero like `idiv`;
        // x % 2^L = x - (q << L) = x - ((x + bias) & -2^L).
        if k > 1 && (k & (k - 1)) == 0 && k <= (1i128 << 30) {
            let l = k.trailing_zeros();
            // The quotient only reads the dividend: when it already sits in a register of full
            // width, use that register instead of copying it to `rcx` first.
            let direct = match ra.a.place(a) {
                Loc::Reg(r) if !rem && ty.bits() == bits && ra.a.imm(a).is_none() => Some(r),
                _ => None,
            };
            let src = match direct {
                Some(r) => r,
                None => {
                    ra.load_ext(e, "rcx", a, ty, bits);
                    "rcx"
                }
            };
            e.line(&format!("mov {}, {}", ra_w("rax"), ra_w(src)));
            // the sign mask shifted right is just the sign bit when L == 1
            if l > 1 {
                e.line(&format!("sar {}, {}", ra_w("rax"), bits - 1));
            }
            e.line(&format!("shr {}, {}", ra_w("rax"), if l > 1 { bits - l } else { bits - 1 }));
            e.line(&format!("add {}, {}", ra_w("rax"), ra_w(src)));
            if rem {
                e.line(&format!("and {}, {}", ra_w("rax"), -(k as i64)));
                e.line(&format!("sub {}, {}", ra_w("rcx"), ra_w("rax")));
                ra.store_dst(e, d, "rcx");
            } else {
                e.line(&format!("sar {}, {}", ra_w("rax"), l));
                ra.store_dst(e, d, "rax");
            }
            return true;
        }
        let (m, sh) = magic_s(k, bits);
        let ms = as_signed(m, bits);
        ra.load_ext(e, "rcx", a, ty, bits);
        e.line(&format!("mov {}, {}", ra_w("rax"), m));
        e.line(&format!("imul {}", ra_w("rcx")));
        if k > 0 && ms < 0 {
            e.line(&format!("add {}, {}", ra_w("rdx"), ra_w("rcx")));
        } else if k < 0 && ms > 0 {
            e.line(&format!("sub {}, {}", ra_w("rdx"), ra_w("rcx")));
        }
        if sh > 0 {
            e.line(&format!("sar {}, {}", ra_w("rdx"), sh));
        }
        // + 1 if the quotient came out negative (round towards zero)
        e.line(&format!("mov {}, {}", ra_w("rax"), ra_w("rdx")));
        e.line(&format!("shr {}, {}", ra_w("rax"), bits - 1));
        e.line(&format!("add {}, {}", ra_w("rdx"), ra_w("rax")));
        if rem {
            e.line(&format!("mov {}, {}", ra_w("rax"), ra_w("rcx")));
            e.line(&format!("imul {}, {}, {}", ra_w("rdx"), ra_w("rdx"), k as i64));
            e.line(&format!("sub {}, {}", ra_w("rax"), ra_w("rdx")));
            ra.store_dst(e, d, "rax");
        } else {
            ra.store_dst(e, d, "rdx");
        }
        return true;
    }
    // unsigned
    let ku = (k as u64) as u128 & ((1u128 << bits) - 1);
    if ku < 2 {
        return false;
    }
    let (m, add, sh) = magic_u(ku, bits);
    ra.load_ext(e, "rcx", a, ty, bits);
    e.line(&format!("mov {}, {}", ra_w("rax"), m));
    e.line(&format!("mul {}", ra_w("rcx")));
    // rdx = high word, rcx = the dividend, still untouched
    if rem {
        e.line(&format!("mov {}, {}", ra_w("rax"), ra_w("rcx")));
    }
    let q = if add {
        e.line(&format!("sub {}, {}", ra_w("rcx"), ra_w("rdx")));
        e.line(&format!("shr {}, 1", ra_w("rcx")));
        e.line(&format!("add {}, {}", ra_w("rcx"), ra_w("rdx")));
        if sh > 1 {
            e.line(&format!("shr {}, {}", ra_w("rcx"), sh - 1));
        }
        "rcx"
    } else {
        if sh > 0 {
            e.line(&format!("shr {}, {}", ra_w("rdx"), sh));
        }
        "rdx"
    };
    if rem {
        if q != "rcx" {
            e.line(&format!("mov {}, {}", ra_w("rcx"), ra_w(q)));
        }
        let imm = if bits == 32 { (ku as u32 as i32) as i64 } else { ku as i64 };
        e.line(&format!("imul {}, {}, {}", ra_w("rcx"), ra_w("rcx"), imm));
        e.line(&format!("sub {}, {}", ra_w("rax"), ra_w("rcx")));
        ra.store_dst(e, d, "rax");
    } else {
        ra.store_dst(e, d, q);
    }
    true
}
