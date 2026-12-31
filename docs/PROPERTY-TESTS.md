# Property tests

A `#[test]` with parameters is a property: `firnc --test` calls it with made up
inputs, and when one fails it shrinks that input to the smallest one that still
fails the same way. Linux only (see "Limits").

```firn
import std.testkit

#[test]
fn sum_stays_small(a: u8, b: u8) {
    testkit.assert_true((a as u32) + (b as u32) < 300, "sum")
}
```

```
property failed: a = 45, b = 255 | seed 1, input 2, shrunk in 56 runs |
replay: firnc --test sum.fi --test-replay=sum_stays_small:45.255 | assert failed: sum
```

The report is one line: the smallest input, how it was found, the command that
runs exactly that input again, and the reason. A failed assert, a panic
(overflow, bounds, division by zero), a broken contract, a crash, a blown stack
and the time limit all count as failures.

## Flags

| flag | meaning |
|---|---|
| `--test-seed=<n>` | seed of the inputs (default 1); the same seed gives the same run |
| `--test-cases=<n>` | inputs per property (default 100) |
| `--test-replay=<name>:<choices>` | run one input again, as printed by the report |
| `--test-contracts` | also test functions with `requires` / `ensures` |
| `--test-limit=<s>` | time limit, here per input |

## What can be generated

All integer types, `bool`, `f32`, `f64` (with NaN and the infinities), `char`,
`str`, arrays of 1 to 256 elements, tuples, `Vec[T]`, structs and enums of
these, recursive types through a `Vec`, and reference or `inout` parameters of
them. Edge values (0, 1, the ends of the range) come up often. A type that
cannot be generated (pointer, function value, another generic) is a compile
error that names the parameter.

## Contracts as tests

`firnc --test-contracts file.fi` needs no written test: every function of your
own files with `requires` or `ensures` is called with inputs that satisfy
`requires`; `ensures` and panics decide. A `main` in the file is left out.

* Skipped functions are listed with the reason on stderr: not pure (as in
  [CONTRACTS.md](CONTRACTS.md); this includes writing a field or an element),
  raw pointer parameters, generic, `extern`, a parameter that cannot be
  generated.
* A `requires` that rejects every input makes the property fail ("gave up"):
  nothing was tested.
* `--opt-level=release-fast` is refused, it has no contract checks.
* A condition the compiler can prove false is still a compile error.

## How it works

Every generator only asks for numbers ("choices") where a smaller number means a
simpler value (`lib/std/prop/values.fi`). The shrinker (`shrink.fi`) deletes,
zeroes and lowers those numbers and moves weight from one into another, so it
needs no code per type and replay is just the list of numbers. The idea is the
one of Hypothesis. Each input runs in a forked child that records its choices in
shared memory; a candidate counts only when it fails with the same message and
place, so shrinking does not wander to a different bug. The compiler side
(`compiler/src/proptest/`) writes one generator per parameter type and one
runner per property.

## Limits

* No `fork` on Windows: property tests and contract tests are skipped there and
  named on stderr; plain tests still run. firnc1 has no test runner; it
  compiles the same source as an ordinary program.
* Shrinking stops after 4000 runs or 30 seconds, so a property that fails by
  time limit may not reach the smallest input.
* A property that gets fewer accepted inputs than asked (a narrow `requires`)
  passes with what it got; only zero accepted inputs fails.
* The search is random, not exhaustive: a narrow bug may need another seed or
  more cases.

Gate: `bash tools/proptest/run.sh`.
