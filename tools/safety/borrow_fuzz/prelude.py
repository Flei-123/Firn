"""Firn helpers every generated program starts with (no `unsafe` anywhere)."""

PRELUDE = """import std.rt
import std.vec
import std.map
import std.sync
import std.deque

struct Cell { x: u32 }
struct SBox { s: str }
struct RBox { r: &Cell }
enum SOpt { Nothing, Just(str) }
struct NBox { inner: SBox }
struct CBox { f: fn() -> u32 }
struct Bag { b: rt.Buf }

fn pick_s(a: str, b: str, c: bool) -> str { return if c { a } else { b } }
fn pick_r(a: &Cell, b: &Cell, c: bool) -> &Cell {
    if c { return a }
    return b
}
fn head_d(d: *mut Deque[str]) -> str {
    var out: str = "z"
    deque_pop_front[str](d, &out)
    deque_push_front[str](d, out)
    return out
}
fn wrap_s(a: str) -> SBox { return SBox { s: a } }
fn reader_s(a: str) -> fn() -> u32 { return || a[0] as u32 }
fn head_s(b: *mut rt.Buf) -> str { return rt.buf_str(b) }
fn head_r(v: &Vec[Cell]) -> &Cell { return &v[0] }
fn store_s(h: inout SBox, a: str) { h.s = a }
fn keep_s(l: inout Vec[str], a: str) { l.push(a) }

fn grow_b(b: *mut rt.Buf) {
    for g in 0..600 { rt.buf_push(b, 66) }
}
fn free_b(b: *mut rt.Buf) {
    rt.buf_free(b)
    rt.buf_push(b, 67)
}
fn grow_v(v: inout Vec[Cell]) {
    for g in 0..600 { v.push(Cell { x: 2 }) }
}
fn refill(h: inout SBox, b: *mut rt.Buf) { h.s = rt.buf_str(b) }
fn regrow(b: *mut rt.Buf) -> str {
    grow_b(b)
    return rt.buf_str(b)
}
fn run(f: fn()) { f() }
fn eat_b(b: rt.Buf) {
    var w = b
    rt.buf_free(&w)
}
"""
