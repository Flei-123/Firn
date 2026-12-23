# borrowcheck

Rules B1, B2, B3 and B5 of `docs/SAFETY.md` (O3); B4 lives in `../escape.rs`. Called once per program from `mod.rs::hook_check`
after the types are known. `--borrow=off|on|strict` is parsed in `../borrowmode.rs`.

- `flow.rs`: walks a function in execution order. `state.rs`: which local points into which place, and why it is dead.
- `views.rs`: what the value of an expression points into. `path.rs`: names of places (`w.buf`, `v`).
- `invalidate.rs`: which calls free or grow a buffer; everything but four runtime primitives comes from the callee's body.
- `refaddr.rs`: B3. `report.rs`: the texts.

Twin in firnc1: `lib/firnc1/borrow*.fi` (same texts and positions). Tests: `tools/safety/borrow.sh`, `tests/7060`,
`tests/neg/7061`-`7066`, `7076`. Audit before a stricter rule: `tools/safety/safety_audit.sh`.
