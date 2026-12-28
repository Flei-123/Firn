// SPDX-License-Identifier: MPL-2.0
//! **Loop idiom: the hand written copy loop becomes one block copy.**
//!
//! Sister pass of `memset.rs`. It recognises the counting loop
//!
//! ```text
//! P:    ...                          <- pre-header
//!       br H
//! H:    %i = phi [P %zero, B %i2]
//!       %c = cmp.lt.u64 %i, %n
//!       brcond %c, B, X
//! B:    %o = mul %i, 8               <- scale (absent for 1 byte, or `shl`)
//!       %s = add %src, %o
//!       %v = load.u64 %s
//!       %d = add %dst, %o
//!       store.u64 %v, %d
//!       %i2 = add %i, 1
//!       br H
//! ```
//!
//! and replaces it by `Op::MemCopy { dst, src, n, esz }` in the pre-header
//! (`rep movsb` / `rep movsd` / `rep movsq` on x86-64).
//!
//! ## Why overlap is no problem
//!
//! The loop copies element by element in FORWARD direction: load element `i`,
//! store element `i`, next. `rep movs{b,d,q}` is DEFINED as exactly that
//! sequence (each repetition loads one element and stores one element, in
//! ascending order, with DF = 0), so the result is identical for every
//! overlap: `a[i+1] = a[i]` (a fill with `a[0]`) gives the same bytes as the
//! loop, and so does `dst = src + 3` with 8 byte elements. A hand rolled
//! 16 byte block loop would NOT have this property (it reads 16 bytes before
//! it writes any of them), which is why the pass uses the string instructions.
//! The processor may take a slow path for overlapping operands, but never a
//! different result.
//!
//! ## Conditions (each one is necessary)
//!
//! * Body = address arithmetic + EXACTLY ONE load + ONE store of the loaded
//!   value, same width (8, 32 or 64 bit, no floats) + the increment. Any other
//!   instruction would be an effect the string instruction does not have.
//! * Both addresses are `base + counter * esz` with `esz` = the access width, bases
//!   defined outside the loop; start 0, step 1; the compare is UNSIGNED and
//!   64 bit wide (a signed `n < 0` runs zero times, `rcx = -1` would not).
//! * Further counters (`k = k + 1` next to `i`, any start value) may index
//!   an operand. Behind the loop they stand at `start + n`, so a use outside
//!   gets that value. Nothing else defined in the loop is used outside of it.
//! * Constant trip counts below 16 elements stay loops (start-up cost of `rep`).
//! * Only the checks-free form (`add`/`mul`/`shl`/`ptradd`) is matched, i.e.
//!   release-fast; the checked forms contain a panic exit the instruction
//!   would drop.
//! * `opt.rs` gates the pass per target; all three back ends lower `MemCopy`.
//!
//! Switch off with `--no-pass=memcpy`.

mod emit;
mod pattern;
mod rewrite;

pub(crate) use emit::{emit_copy_mem, emit_rep, sites_get, sites_set, LABELS};
pub use rewrite::recognise;
