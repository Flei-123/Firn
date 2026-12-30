# compiler/src/proptest

Property tests (docs/PROPERTY-TESTS.md): turns `#[test]` functions with
parameters, and with `--test-contracts` functions with clauses, into Firn source
for the test binary.

Entry points: `plan` (from `frontend.rs`, adds the runner), `request` and
`runtime_imports` (from `main.rs` / `modules.rs`), `Settings` (command line).

| file | job |
|---|---|
| `plan.rs` | which cases the binary has, what is skipped and why |
| `generators.rs` | one generator function per parameter type |
| `harness.rs` | body and runner case of one property |
| `contracts.rs` | candidates, skip reasons, the `requires` predicate |
| `library.rs` | names of the runtime functions in `lib/std/prop` |
| `settings.rs` | the `--test-*` flags |

Tests: `cargo test proptest`, gate `tools/proptest/run.sh`.
