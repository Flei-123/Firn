# own/fir: ownership on FIR

Entry points: `prepare`, `run`, `root_names`, `wants_runtime` in `mod.rs`.

1. `prep.rs`, `index.rs`, `slots.rs`: per-function facts (CFG, definitions, private stack cells).
2. `summary.rs`, `borrow.rs`, `quiet.rs`: what a callee does with its arguments.
3. `sites.rs`, `flow.rs`, `parent_child.rs`, `tree.rs`: which value may hold which allocation, and which children belong to a parent.
4. `live.rs`, `edge.rs`, `carried.rs`: where an object dies.
5. `insert.rs`, `glue.rs`, `reuse.rs`, `reuse_apply.rs`, `append.rs`: rewrite the function.

`registry.rs` names the runtime functions. A new kind of producer or free starts there.

Tests: `tools/ownership/run.sh` (cases per rule) and `tools/ownership/tree_fuzz.py` (random programs, all modes against `off`).
