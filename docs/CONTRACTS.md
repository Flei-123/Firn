# Contracts: `requires`, `ensures`, `#[no_panic]`

Status: firnc0 implements everything below. firnc1 parses the clauses and
checks them at run time, but has no prover yet: it accepts a call or return
that firnc0 rejects as false (the program then stops with exit 101), and it
does not know `#[no_panic]`. Until the two agree, no file under `lib/` may use
contracts. The open differences are listed in `tools/contracts/twin_gaps.txt`.

```firn
fn at(v: &Vec[i32], i: usize) -> i32
    requires i < v.len()
{
    return v[i]            // no bounds check: the condition covers it
}
```

`requires` and `ensures` stand between the result type and the body, each may
appear several times. `result` is the return value inside `ensures`, `old(e)`
the value of `e` at entry. The three words are contextual, not reserved.
Conditions may not have effects: parameters, fields, constants, arithmetic,
comparisons, `&& || !`, `len`/`is_empty`/`get`/`cap` of a `Vec`, `str` or
array, and functions that only compute.

## What happens at a call

| the compiler finds the condition | result |
|---|---|
| proven | no code |
| proven false | compile error with the condition and the known values |
| neither | run-time check in `dev`, `dev-fast`, `release-safe` (exit 101) |

The panic names the condition; the caller and its line are in the `at ..` lines
below it. `ensures` works the same way at each `return`, and a caller may use
it after `let x = f(..)`.

`release-fast` checks nothing. An unproven condition is never turned into an
assumption there, so a broken contract adds no undefined behaviour of its own.

## Ways in that are always checked

Function values, `dyn`, interface methods, method calls `x.m(..)`, calls inside
`match` arms and closures go through the checked entry `f`. Only a direct call
that was proven uses the unchecked one (`f__impl`; these names show up in panic
traces). Method calls are therefore never elided yet, and a method call that is
provably wrong is found only at run time.

## What the prover can and cannot do

It knows constants, types (`u8` is at most 255), lengths, tests on the way in,
early returns, `for` ranges, loop counters that only move one way, `requires`
of the current function and `ensures` of callees, and linear relations between
values (`i < n`, `i + k <= n`, `a <= b`).

It has no loop invariants and does not join what two branches established. It
does not reason about products of two values, about what a `match` or closure
does, or about array contents. A value reachable through memory is forgotten at
every write through a place and every call of a function that is not pure.
Arithmetic in `#[unchecked]` code and `+%` / `+|` proves nothing.

The answer does not depend on the optimization level or on a cache.

## `#[no_panic]`

Every bounds, overflow, division, narrowing and contract check inside the
function has to be proven, and every call has to go to a `#[no_panic]` function
or a reading builtin. Otherwise compilation fails and lists each open point. It
says nothing about termination, stack depth or running out of memory.

## What this does not guarantee

This is not a verified compiler: the prover, the code generator and the
optimizer are trusted. Data shared between threads through `unsafe` code can
change under a fact.

## Examples

```firn
fn clamp(x: i32, lo: i32, hi: i32) -> i32
    requires lo <= hi
    ensures result >= lo && result <= hi
{ .. }

#[no_panic]
fn sum3(a: &[i32; 3]) -> i64 { .. }

fn add_one(v: inout Vec[i32])
    ensures v.len() == old(v.len()) + 1
{ v.push(1) }

fn half(n: u32) -> u32 requires n > 1 { return n / 2 }
// half(1)  ->  error: this call breaks 'requires n > 1' of 'half'; known here: n = 1

if i < v.len() {
    v.pop()
    at(&v, i)          // the pop killed the fact: checked at run time
}
```

Tests: `tests/782*.fi`, `tests/783*.fi`, `tests/neg/784*.fi`, `tools/contracts/run.sh`,
`tools/contracts/twin.sh`. Code: `compiler/src/contracts/`, `lib/firnc1/contract*.fi`.
