# Effects: a signature says which outside resources a function touches

Roadmap r1866. User documentation: [docs/EFFECTS.md](../EFFECTS.md). This file
holds the decisions and why they were taken.

## Syntax

```
fn load(path: str) -> str needs fs { ... }
fn pure_part(x: i64) -> i64 needs nothing { ... }
fn now() -> i64 assumes clock { ... }
extern fn getpid() -> i32 assumes process;
```

* `needs SET` - checked: the compiler computes the real set and refuses the
  function when something is missing.
* `assumes SET` - trusted: the body (or the foreign code) is not looked into,
  callers see exactly `SET`. It is the escape hatch for what cannot be resolved
  and it is greppable, like `unsafe`.
* `SET` is `nothing` or a comma list of `fs`, `net`, `clock`, `random`,
  `process`, `env`, `ffi`, `console`.
* Both words are contextual and stand where `requires` / `ensures` stand. No
  existing identifier breaks.

`console` (standard input, output, error) is one more name than the roadmap
listed. Without it `needs nothing` would allow printing, which is outside
access.

## Semantics

A function without a clause is inferred and is never an error, so existing code
compiles unchanged. A program without any clause (and without
`--require-needs`) runs no analysis at all.

`needs` / `assumes` have no run-time meaning: no code, no data.

`--require-needs` makes a clause mandatory for every exported function of the
project's own modules.

## Where the analysis runs

On the raw FIR, directly after lowering, in both compilers. Reasons:

* Every implicit call is visible there (operator methods, `defer`, `for` over
  an iterator, f-strings, derived methods). An analysis of the syntax tree has
  to find each of them itself and misses the next one somebody adds.
* Generics are instantiated, methods are resolved.
* firnc0 and firnc1 produce the same FIR text, so one algorithm gives the same
  answer in both.
* `check` stops after lowering, so `check` and `build` agree.

The result is the least fixed point over the call graph. A function also has a
*descriptor summary*: the parameters it uses as a file descriptor. It is
resolved at each call site, so that `write_everything(fd, ..)` means `console`
when the caller passes `1` and nothing new when the caller passes what it just
opened.

## The primitives

Outside access only happens through these FIR instructions:

| instruction | effect |
|---|---|
| `syscall` with a constant number | by number table; a number not in the table is `unknown` |
| `syscall` with a computed number | `unknown` |
| call of a function with no body (`extern fn`) | `ffi`, or the `assumes` set of the declaration |
| indirect call (function value, closure, `dyn`, `async`) | `unknown` |
| inline `asm` | `unknown` |
| volatile memory access (MMIO) | `unknown` |

`unknown` is not a resource: it cannot be written in a clause. A function that
declares a set and reaches `unknown` is refused.

Descriptor operations (`read`, `write`, `lseek`-like calls on an existing
descriptor) depend on where the descriptor comes from: the constants 0, 1, 2 are
`console`; a result of a system call in the same function is already counted
with that call; a parameter goes into the descriptor summary; anything else
(a struct field, a global) is `unknown`. Releasing or waiting on a descriptor
(`close`, `fcntl`, `dup`, `poll`) is not counted.

Memory, threads, futexes, signal masks, `exit` and the panic path are not
outside resources.

## Standard library mapping

The library is not special cased in the compiler. Most of it is inferred from
its system calls. Where the source cannot say it (clock through the vDSO, a
socket kept in a struct, the environment block read from memory), the function
carries `assumes`. `grep -rn 'assumes ' lib/std` lists every one of them.

## Unresolved calls and limits

Listed for users in [docs/EFFECTS.md](../EFFECTS.md#limits).

## Cache interaction

The set of a function depends on the bodies of everything it calls, so a check
of the changed functions only (`compiler/src/recheck/`) is not enough. When a
program contains a `needs` clause (or runs with `--require-needs`), the partial
check asks for a full one and no partial
state is stored, exactly like contracts do. The verdict of an unchanged program
is keyed by all sources and all flags and stays valid. Programs without clauses
keep the fast path.

Storing the sets per function in the recheck state would keep the fast path for
programs with clauses; it is a later optimisation with the same observable
behaviour.

## Test substitutes

One seam per resource in the `std` function that carries it, switched by
`std.testbuild.on()`, which is constant: true only under `--test`, where the
compiler takes the file twin `testbuild.testing.fi`. Release builds therefore
contain neither the branch nor the substitute. A run-time hook in every build
was rejected: it costs a load and a branch in each call. The hooks in
`std/testfake.fi` are marked `assumes nothing`: a substitute is no outside
access of the program, and clauses must not differ between builds.
Effect handlers (Koka, Eff, Blood) and interfaces passed as parameters (Go,
Capabilities) replace effects by construction but change signatures; see below.
User text and the open syntax question: [../TEST-SUBSTITUTES.md](../TEST-SUBSTITUTES.md).

## Alternatives considered

* **Koka** (row-polymorphic effect types): sets are part of every function type,
  including function values, so higher-order code stays precise. It needs type
  inference over rows in both compilers and changes what existing function types
  mean. Rejected for now; the price here is that a call through a function value
  is `unknown`.
* **Blood** (`needs` / `provide` with handlers, github.com/anomalyco/blood,
  `docs/guide/effects.md`, MIT, ideas only): an effect is an interface the
  caller provides, which gives substitutes for free. Every outside access then
  goes through a dynamic handler, which costs time in every build and forces
  clauses through all signatures. The word `needs` is taken from there.
* **Capabilities as parameters**: explicit and precise, but every existing
  signature would change.
* **Analysis on the syntax tree** (like `contracts/purity.rs`): good enough to
  say "only computes", not sound for implicit calls.
* **A compiler table of std module names**: a second place to keep in step with
  the library. Replaced by `assumes` in the source.
