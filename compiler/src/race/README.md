# compiler/src/race

The race check of `--race=warn|error|off` (docs/THREADS.md): a `static mut` of the program that two threads can reach
while one of them writes it without a lock.

- Entry point: `race::hook_check`, called by `sema.rs` after the type check; options are set by `main.rs`.
- `trace.rs` reads the steps (`steps.rs`: accesses, calls, locks, threads) of one function off its syntax tree,
  `traces.rs` keeps those of the functions that matter; a partial check (`recheck/`) reuses them.
- `walk.rs` follows the steps from `main` and from every thread start; `verdict.rs` decides.
- Twin in the self-hosted compiler: `lib/firnc1/racecheck.fi`.
- Tests: `tools/langprobe/threads.probe`, `tests/7600-7619`, `tests/neg/`.
