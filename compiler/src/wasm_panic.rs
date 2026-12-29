// SPDX-License-Identifier: MPL-2.0
//! **Panic sites of wasm32** -- the WebAssembly side of `panic_table.rs`.
//!
//! A checked operation calls `__firn_panic`. Its signature depends on who
//! reads the text:
//!
//! * `#[panic_handler]`: `(index, address, length, a, b, code, unsigned)` --
//!   the handler may keep the pointer, so the whole text has to be static.
//! * otherwise: `(flags, m0, m1, a, b)`. The shared openings and paths of
//!   `panic_table` stand once in the string table and the position is in the
//!   operands themselves (`m0 = opening | file << 12`,
//!   `m1 = line << 8 | column`), so a site costs no data at all.
//!   `m1 == 0`: the opening is the whole message.

use crate::fx::HashMap;
use crate::panic_table::{split, Pool};
use crate::wasm_enc::{self as w, Ins, VT};
use crate::wasm_rt::{n, push, Env, EXIT_PANIC};

// The shifts keep common operands within three octets of signed LEB128.
const FILE_SHIFT: u32 = 12;
const COLUMN_BITS: u32 = 8;
/// Lines from here on do not fit `m1`; such a message is stored whole.
const LINE_LIMIT: u32 = 1 << (31 - COLUMN_BITS);
/// Octets of one `(offset, length)` entry of the string table, as a shift.
const ENTRY_SHIFT: i32 = 3;
/// `:4294967295:65535`, rounded up.
const POSITION_ROOM: usize = 24;

/// The operands of every message, and the string table they refer to.
pub(crate) struct Sites {
    /// message -> `(m0, m1)`; empty until `place` when a handler reads them
    pub(crate) args: HashMap<String, (u32, u32)>,
    /// `(offset, length)` entries followed by the texts; offsets count from
    /// the start of the table
    pub(crate) table: Vec<u8>,
    /// Octets the trampoline needs to put the longest message together.
    pub(crate) room: usize,
}

pub(crate) fn sites(msgs: &[String]) -> Sites {
    let mut pool = Pool::default();
    let args = msgs.iter().map(|m| (m.clone(), operands(&mut pool, m))).collect();
    let longest = msgs.iter().map(|m| m.len()).max().unwrap_or(0);
    Sites { args, table: string_table(&pool.texts), room: longest + POSITION_ROOM }
}

/// First operand of a call without handler.
pub(crate) fn flags(index_form: bool, unsigned: bool) -> u32 {
    u32::from(index_form) | u32::from(unsigned) << 1
}

fn operands<'a>(pool: &mut Pool<'a>, msg: &'a str) -> (u32, u32) {
    if let Some((opening, file, line, col)) = split(msg) {
        if line < LINE_LIMIT && u32::from(col) < 1 << COLUMN_BITS {
            let (opening, file) = (u32::from(pool.id(opening)), u32::from(pool.id(file)));
            if opening < 1 << FILE_SHIFT {
                return (opening | file << FILE_SHIFT, line << COLUMN_BITS | u32::from(col));
            }
        }
    }
    (u32::from(pool.id(msg)), 0)
}

fn string_table(texts: &[&str]) -> Vec<u8> {
    let mut at = texts.len() << ENTRY_SHIFT;
    let mut out = Vec::new();
    for s in texts {
        out.extend_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        at += s.len();
    }
    for s in texts {
        out.extend_from_slice(s.as_bytes());
    }
    out
}

// Parameters of `__firn_panic` without handler, then its two locals.
const FLAGS: u32 = 0;
const M0: u32 = 1;
const M1: u32 = 2;
const VALUE_A: u32 = 3;
const VALUE_B: u32 = 4;
const POS: u32 = 5;
const ENTRY: u32 = 6;

/// The panic of the checked arithmetic -- `panic_rt.rs::trampoline_asm`,
/// the same two writes to file descriptor 2:
///
/// ```text
/// <message>               (first write)
///  (a=<N> b=<M>)\n        (second write; " (index=<N> len=<M>)" for an index)
/// ```
///
/// then exit code 101. With a `#[panic_handler]` the handler gets the five
/// values of `panic_rt::HANDLER_SIG` instead, and exit code 101 follows if
/// it comes back.
pub(crate) fn panic(wm: &mut w::Module, e: &Env) -> Result<(), String> {
    use Ins::*;
    let mut b = Vec::new();
    let (params, locals): (&[VT], &[VT]) = if e.handler.is_some() {
        (&[VT::I32, VT::I32, VT::I32, VT::I64, VT::I64, VT::I64, VT::I32], &[])
    } else {
        (&[VT::I32, VT::I32, VT::I32, VT::I64, VT::I64], &[VT::I32, VT::I32])
    };
    if let Some(h) = e.handler {
        // the parameters 1..=5 are the handler's address, length, a, b, code
        b.extend([LocalGet(1), n(w::I64_EXTEND_I32_U), LocalGet(2), n(w::I64_EXTEND_I32_U)]);
        b.extend([LocalGet(3), LocalGet(4), LocalGet(5), Call(h)]);
        if e.handler_ret.is_some() {
            b.push(Drop);
        }
    } else {
        write_message(&mut b, e);
        write_values(&mut b, e);
    }
    b.extend([I32Const(EXIT_PANIC), Call(e.h_exit), Unreachable]);
    push(wm, e.panic, params, &[], locals, b, "__firn_panic")
}

/// Copies `len` octets of a fixed literal to the write position.
fn literal(b: &mut Vec<Ins>, at: u32, len: i32) {
    use Ins::*;
    b.extend([LocalGet(POS), I32Const(at as i32), I32Const(len), MemoryCopy]);
    b.extend([LocalGet(POS), I32Const(len), n(w::I32_ADD), LocalSet(POS)]);
}

/// Leaves the address of the table entry of `id` (on the stack) in `ENTRY`.
fn entry(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    b.extend([I32Const(ENTRY_SHIFT), n(w::I32_SHL), I32Const(e.panic_strings as i32), n(w::I32_ADD), LocalSet(ENTRY)]);
}

/// Pushes address and length of the text whose entry is in `ENTRY`.
fn text(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    b.extend([LocalGet(ENTRY), Load(w::I32_LOAD, 0), I32Const(e.panic_strings as i32), n(w::I32_ADD)]);
    b.extend([LocalGet(ENTRY), Load(w::I32_LOAD, 4)]);
}

/// Appends the text whose id is on the stack to the write position.
fn append_text(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    entry(b, e);
    b.push(LocalGet(POS));
    text(b, e);
    b.push(MemoryCopy);
    b.extend([LocalGet(POS), LocalGet(ENTRY), Load(w::I32_LOAD, 4), n(w::I32_ADD), LocalSet(POS)]);
}

/// Appends `:<number>`, the number being on the stack.
fn append_position(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    // the number is below the colon on the stack, so it moves to ENTRY first
    b.push(LocalSet(ENTRY));
    b.extend([LocalGet(POS), I32Const(i32::from(b':')), Store(w::I32_STORE8, 0)]);
    b.extend([LocalGet(POS), I32Const(1), n(w::I32_ADD), LocalGet(ENTRY), n(w::I64_EXTEND_I32_U), I32Const(1), Call(e.dec), LocalSet(POS)]);
}

fn write_message(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    b.extend([LocalGet(M1), n(w::I32_EQZ), If]);
    b.push(LocalGet(M0));
    entry(b, e);
    b.push(I32Const(2));
    text(b, e);
    b.extend([Call(e.h_write), Drop]);
    b.push(Else);
    b.extend([I32Const(e.buf as i32), LocalSet(POS)]);
    b.extend([LocalGet(M0), I32Const((1 << FILE_SHIFT) - 1), n(w::I32_AND)]);
    append_text(b, e);
    b.extend([LocalGet(M0), I32Const(FILE_SHIFT as i32), n(w::I32_SHR_U)]);
    append_text(b, e);
    b.extend([LocalGet(M1), I32Const(COLUMN_BITS as i32), n(w::I32_SHR_U)]);
    append_position(b, e);
    b.extend([LocalGet(M1), I32Const((1 << COLUMN_BITS) - 1), n(w::I32_AND)]);
    append_position(b, e);
    write_buffer(b, e);
    b.push(End);
}

fn write_buffer(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    b.extend([I32Const(2), I32Const(e.buf as i32), LocalGet(POS), I32Const(e.buf as i32), n(w::I32_SUB), Call(e.h_write), Drop]);
}

fn write_values(b: &mut Vec<Ins>, e: &Env) {
    use Ins::*;
    let number = |b: &mut Vec<Ins>, value: u32| {
        b.extend([LocalGet(POS), LocalGet(value)]);
        b.extend([LocalGet(FLAGS), I32Const(1), n(w::I32_SHR_U), Call(e.dec), LocalSet(POS)]);
    };
    b.extend([I32Const(e.buf as i32), LocalSet(POS)]);
    b.extend([LocalGet(FLAGS), I32Const(1), n(w::I32_AND), If]);
    literal(b, e.lit_idx, 8);
    b.push(Else);
    literal(b, e.lit_a, 4);
    b.push(End);
    number(b, VALUE_A);
    b.extend([LocalGet(FLAGS), I32Const(1), n(w::I32_AND), If]);
    literal(b, e.lit_len, 5);
    b.push(Else);
    literal(b, e.lit_b, 3);
    b.push(End);
    number(b, VALUE_B);
    literal(b, e.lit_close, 2);
    write_buffer(b, e);
}

/// The decimal text of `v` at `pos` -> the position behind it. Signed
/// unless `unsigned` is set; `-MIN` stays MIN as a bit pattern and is then
/// read unsigned -- `9223372036854775808`, the same trick as
/// `.Lpanic_i64_dec`.
///
/// Params: 0 pos, 1 v, 2 unsigned. Locals: 3 lo, 4 hi, 5 t.
pub(crate) fn dec(wm: &mut w::Module, e: &Env) -> Result<(), String> {
    use Ins::*;
    let mut b = Vec::new();
    b.extend([LocalGet(2), n(w::I32_EQZ), If]);
    b.extend([LocalGet(1), I64Const(0), n(w::I64_LT_S), If]);
    b.extend([LocalGet(0), I32Const(45), Store(w::I32_STORE8, 0)]);
    b.extend([LocalGet(0), I32Const(1), n(w::I32_ADD), LocalSet(0)]);
    b.extend([I64Const(0), LocalGet(1), n(w::I64_SUB), LocalSet(1)]);
    b.extend([End, End]);
    b.extend([LocalGet(1), n(w::I64_EQZ), If]);
    b.extend([LocalGet(0), I32Const(48), Store(w::I32_STORE8, 0)]);
    b.extend([LocalGet(0), I32Const(1), n(w::I32_ADD), Return]);
    b.push(End);
    b.extend([LocalGet(0), LocalSet(3)]);
    b.push(Loop);
    b.extend([
        LocalGet(0),
        LocalGet(1),
        I64Const(10),
        n(w::I64_REM_U),
        n(w::I32_WRAP_I64),
        I32Const(48),
        n(w::I32_ADD),
        Store(w::I32_STORE8, 0),
    ]);
    b.extend([LocalGet(0), I32Const(1), n(w::I32_ADD), LocalSet(0)]);
    b.extend([LocalGet(1), I64Const(10), n(w::I64_DIV_U), LocalTee(1), n(w::I64_EQZ), n(w::I32_EQZ), BrIf(0)]);
    b.push(End);
    // the digits came out backwards: reverse [lo, hi]
    b.extend([LocalGet(0), I32Const(1), n(w::I32_SUB), LocalSet(4)]);
    b.extend([Block, Loop]);
    b.extend([LocalGet(3), LocalGet(4), n(w::I32_GE_U), BrIf(1)]);
    b.extend([LocalGet(3), Load(w::I32_LOAD8_U, 0), LocalSet(5)]);
    b.extend([LocalGet(3), LocalGet(4), Load(w::I32_LOAD8_U, 0), Store(w::I32_STORE8, 0)]);
    b.extend([LocalGet(4), LocalGet(5), Store(w::I32_STORE8, 0)]);
    b.extend([LocalGet(3), I32Const(1), n(w::I32_ADD), LocalSet(3)]);
    b.extend([LocalGet(4), I32Const(1), n(w::I32_SUB), LocalSet(4)]);
    b.push(Br(0));
    b.extend([End, End]);
    b.push(LocalGet(0));
    push(wm, e.dec, &[VT::I32, VT::I64, VT::I32], &[VT::I32], &[VT::I32; 3], b, "__firn_dec")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(s: &Sites, id: u32) -> &str {
        let at = (id << ENTRY_SHIFT) as usize;
        let word = |k: usize| u32::from_le_bytes(s.table[k..k + 4].try_into().unwrap()) as usize;
        let (from, len) = (word(at), word(at + 4));
        std::str::from_utf8(&s.table[from..from + len]).unwrap()
    }

    #[test]
    fn operands_rebuild_the_message_and_share_the_parts() {
        let msgs: Vec<String> = ["panic: division by zero in 'u8 / u8' at lib/a.fi:12:5", "panic: division by zero in 'u8 / u8' at lib/a.fi:4000:200"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let s = sites(&msgs);
        for m in &msgs {
            let (m0, m1) = s.args[m];
            let text = format!(
                "{}{}:{}:{}",
                text_of(&s, m0 & ((1 << FILE_SHIFT) - 1)),
                text_of(&s, m0 >> FILE_SHIFT),
                m1 >> COLUMN_BITS,
                m1 & ((1 << COLUMN_BITS) - 1)
            );
            assert_eq!(&text, m);
        }
        assert_eq!(s.table.len(), 2 * 8 + "panic: division by zero in 'u8 / u8' at ".len() + "lib/a.fi".len());
    }

    #[test]
    fn a_text_without_a_position_is_stored_whole() {
        let msg = "panic: no position".to_string();
        let s = sites(std::slice::from_ref(&msg));
        let (m0, m1) = s.args[&msg];
        assert_eq!((text_of(&s, m0), m1), (msg.as_str(), 0));
    }
}
