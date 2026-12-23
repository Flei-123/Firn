# own: automatic ownership

Frees heap objects at their last use, so the collector has less to do. What cannot be proven stays with the collector. Design, rules and measurements: `docs/OWNERSHIP.md`.

- `mod.rs`: modes (`off`, `on`, `check`, `strict`) and the AST stage, called from `main.rs`.
- AST stage: `concat.rs` (string chains), `shape.rs`, `fresh.rs`, `borrow.rs`, `reuse.rs` (tree drops), `walk.rs`.
- `fir/`: the FIR stage, called from `opt.rs` (`prepare` before the optimizer, `run` after it).
- Runtime side: `lib/gc/own.fi`.

Tests: `tools/ownership/run.sh`, `tools/ownership/tree_fuzz.py`, `tests/7170_own_match_arms.fi`.
