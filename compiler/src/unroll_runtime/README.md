# unroll_runtime

Partial unrolling of small counted loops (`while i < n`, step one, test at the top or bottom) whose
limit is only known at run time. Four copies run in front of the original loop, which does the rest.
All checks of the body are kept in every copy.

- Entry point: `run`, the `unroll-runtime` step in `../opt_late.rs`.
- `find.rs`: loop shapes; `profit.rs`: loops too short to pay; `apply.rs`: the rewrite.
- Constant trip counts: `../unroll.rs`.
- Tests: `tests/7808_runtime_unroll.fi`, `tests/7809_runtime_unroll_overflow.fi`,
  `tests/7810_runtime_unroll_index.fi`.
