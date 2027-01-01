# borrowcheck

Rules B1, B2, B3 and B5 of `docs/SAFETY.md` (O3, G28); B4 lives in `../escape.rs`. Called once per program from
`mod.rs::hook_check` after the types are known. `--borrow=off|on|strict` is parsed in `../borrowmode.rs`.

Every name (`h.p`, `v[]`) has a set of owners it looks into (`state.rs`). A function is walked once and yields a summary
(`summary.rs`): which parameter its result looks into and what it stores behind a pointer. A callee without a body
reaches every reference and view argument (`calls.rs::all_arguments`).
Not followed, because `unsafe` answers for them: raw pointers and addresses in integers that are stored through a
pointer, returned as an integer or kept in an integer `static`.

- `handles.rs`: a `gc` handle looks into its object; a write through one handle reaches every other handle of it.
- `closures.rs`: a closure body is walked where it is written; a borrowing closure runs again where it can be called.
- `flow.rs`: walks a function in execution order. `state.rs`: which local points into which place, and why it is dead.
- `views.rs`: what the value of an expression points into. `path.rs`: names of places (`w.buf`, `v`).
- `invalidate.rs`: which calls free or grow a buffer; everything but four runtime primitives comes from the callee's body.
- `calls.rs`: what a call gives back and keeps. `assign.rs`: writes and bindings. `scope.rs`: the end of a scope.
- `raw_storage.rs`: generic containers (`Map`, `Arc`, ...) keep values in raw memory: an instance holds what its type
  arguments hold, and a pointer its functions make of a number points into its storage.
- `types.rs`: which types can hold a view. `refaddr.rs`: B3. `report.rs`: the texts.

Twin in firnc1: `lib/firnc1/borrow*.fi` (same texts and positions). Tests: `tools/safety/borrow.sh`, `tests/7060`,
`tools/safety/borrow/view_*`, `tests/7580`, `tests/neg/4728`, `7061`-`7066`, `7076`, `7581`, `7582`,
`tools/langprobe/safety.probe`. Audit before a stricter rule: `tools/safety/safety_audit.sh`.
