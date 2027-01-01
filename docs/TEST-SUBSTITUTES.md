# Test substitutes: replacing clock, random bytes and files

A test can swap the three resources that make results differ from run to run.
They carry the names of the `needs` clauses ([EFFECTS.md](EFFECTS.md)).

```
import std.mock
import std.testkit
import std.time

#[test]
fn an_hour_passes_at_once() {
    mock.clock_set(0)
    time.sleep_ms(3600000)
    testkit.assert_eq_i64(time.now_unix_ms(), 3600000)
}
```

| resource | on | off | what the test sees |
|---|---|---|---|
| `clock` | `mock.clock_set(unix_ms)`, `mock.clock_advance(ms)` | `mock.clock_restore()` | a clock that stands still; `time.sleep_ms` moves it and returns at once |
| `random` | `mock.random_seed(n)` | `mock.random_restore()` | a fixed byte stream for `std.crypto.random` and everything seeded from it (`rng.new_os`, `uuid`) |
| `fs` | `mock.files_begin()` | `mock.files_end()` | an empty private directory in place of the root |

Use `defer mock.files_end()`. Every test case runs in its own process, so a
substitute never reaches the next test. Switch substitutes on before starting
threads; the state is not synchronized.

The sandbox holds the current working directory, the temporary directory and
`/tmp`, all empty. Relative paths start at the working directory, `..` stops at
the root of the sandbox.

## Only in test builds

Under `--test` the compiler takes `x.testing.fi` in place of `x.fi` when both
exist (the same rule as `x.windows.fi`). `std/testbuild.fi` is the one library
file with such a twin and answers "is this a test build". Release builds
contain neither the branches nor the substitutes; a `dev` build keeps one call
per seam. Calling `std.mock`'s substitutes outside `--test` stops the program.
The self-hosted compiler has no `--test`, so it always builds the real thing.

## Seams

| resource | the one place that asks |
|---|---|
| clock | `std.vdso.clock_gettime`, `std.time.sleep_ms` |
| random | `std.crypto.random.random_source` |
| files | the path handed to the kernel in `std.fs`, `std.dir`, `std.fsx`, `std.io` |

Signatures do not change: a function that reads the replaced clock still
declares `needs clock`, because the same code reads the real one elsewhere.

## Not replaced

* Code that makes the system call itself or uses `rt` directly: `extern`
  functions, `rt.read_file`, `lib/db/vfsos.fi`, `lib/net/dnsmini.fi`,
  `lib/tls/tlsmini.fi`.
* The time zone database of `std.time` and `/etc` lookups done below `std.fs`.
* Waiting with a time limit inside `std.process`, threads and sockets.
* Temporary names of `std.fsx` stay random, so that they stay unique.
* Programs started by the test see the real files and the real clock.
* `chdir` into a directory that exists only in the sandbox.
* Symbolic links: a relative target is taken from the working directory, and
  `readlink` answers with the path inside the sandbox.
* A test that panics leaves its sandbox behind in the temporary directory
  (`testkit` failures remove it).

## Open decision

A test cannot yet *declare* that it touches nothing real. `needs nothing` on a
test that replaces the clock is refused, because the analysis cannot see at
compile time that the substitute is on. Possible forms, none built:

1. A clause on the test, for example `#[test] fn t() replaces clock, fs`: the
   runner switches the substitutes on and the listed resources no longer count.
2. An attribute, `#[test(replace = "clock, fs")]`, with the same meaning.
3. Keep it a library matter, as now.
