# contracts

`requires` / `ensures` / `#[no_panic]` (docs/CONTRACTS.md). Called from
`parser.rs`, `impls.rs`, `sema_generic.rs` (`parse`), `main.rs` (`prepare`,
`prove`), `sema.rs` (the check intrinsic), `lower.rs` and `checkmode.rs`.

- `parse.rs` — the clauses, kept as marker calls at the head of the body.
- `desugar.rs` — splits `f` into body and checked entries (safe by default).
- `walk.rs`, `walk_loop.rs`, `walk_call.rs` — the forward pass over bodies.
- `walk_cond.rs`, `term.rs` — conditions and expressions as constraints.
- `env.rs` — facts and value versions; `linear.rs` — Fourier-Motzkin.
- `purity.rs`, `text.rs`, `lower.rs` — effect-free functions, messages, check code.

firnc1 twin: `lib/firnc1/contract*.fi` (no prover yet). Tests: `tests/78[234]*.fi`, `tools/contracts/run.sh`,
`tools/contracts/twin.sh`,
`cargo test --release contracts`.
