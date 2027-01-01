# Effects: which outside resources a function touches

A signature can say what a function is allowed to reach outside the program.
The compiler computes what it really reaches, over everything it calls, and
refuses the function when something is missing. Design and reasons:
[design/effects.md](design/effects.md).

```
fn load(path: str) -> str needs fs {
    return fs.read_text(path) catch ""
}
```

## Clauses

| clause | meaning |
|---|---|
| (none) | inferred, never an error |
| `needs SET` | checked: the function reaches nothing outside `SET` |
| `needs nothing` | checked: no outside access at all |
| `assumes SET` | trusted: the compiler does not look inside, callers see `SET` |

The clause stands between result type and body, where `requires` / `ensures`
stand. On an `extern fn` it stands before the `;` and only `assumes` is allowed.

| resource | what counts |
|---|---|
| `fs` | files and directories |
| `net` | sockets |
| `clock` | reading time, sleeping, timers, the time zone database |
| `random` | random bytes of the system |
| `process` | starting, signalling and identifying processes |
| `env` | environment variables, working directory, system information |
| `ffi` | calls of `extern fn`: anything may happen behind them |
| `console` | standard input, output and error |

Memory, threads, locks, `exit` and panics are not outside access.

A clause has no run-time cost: it produces no code.

## Messages

```
error: `stamp` declares `needs nothing` but also touches `clock`
  = note: `clock`: stamp -> time.now_unix_ms (app.fi:4) -> ... -> system call 228 (std/time.fi:201)
  = help: needs clock
```

The span is the clause and the help line is the clause to paste. `--diag=json`
carries it as an edit (`safe: false`, because it widens a promise).

A function that declares a set and reaches something the compiler cannot
resolve gets "the compiler cannot tell what all of it reaches", with the chain
that leads there.

## `--require-needs`

Off by default. With the flag, every function named in an `export { .. }` list of
the project's own files must carry `needs` or `assumes`; libraries and
dependency packages are not asked. A project that wants it for good passes the
flag in its build script. Start with `needs nothing`: the compiler then names
what is missing and how it gets there.

A file without an export list exports nothing in this sense, and methods are not
covered.

## Limits

Refused inside a function with `needs` (reported, never silently ignored):

* calls through a function value, including closures, callbacks passed to
  `sort_by`, `map`, thread and pool jobs, scope helpers;
* `dyn` calls (all calls through an interface object), `core.Allocator`;
* `await` and other calls the compiler lowers to indirect calls;
* inline `asm` and volatile memory access;
* system calls with a computed number or a number no resource covers;
* reads and writes on a descriptor of unknown origin: a struct field, a global,
  or a parameter of the function that declares the set.

Function types and interface method signatures cannot carry a clause.

Accounted for in a way that is not exact:

* A descriptor that a call returned counts as covered when the called function
  reaches `fs`, `net` or `process`.
* `close`, `fcntl`, `dup`, `poll`, `fstat` and seeking on an existing descriptor
  are not counted.
* Finalizers that the collector runs, and the collector's own work, are not
  attributed to the allocating function (functions named `__gc_*`).
* Code that reads memory the kernel prepared (the initial stack with arguments
  and environment) through raw pointers is not seen. `std.env` is covered.
* A generic function is checked for each instantiation; one that is never
  instantiated is not checked.
* Tests can replace `clock`, `random` and `fs`
  ([TEST-SUBSTITUTES.md](TEST-SUBSTITUTES.md)); the clauses stay the same.
* `assumes` is believed. `grep -rn 'assumes '` lists every place.
* On Windows targets the dialogs, the secret store and dynamic libraries of
  `std` report `ffi`; environment, processes and time carry their resource.
