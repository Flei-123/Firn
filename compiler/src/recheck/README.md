# recheck: `check` after a small change

A check that passed leaves a state file (`objects/<key>.rc`): the text and declarations of every module and what the
checker found out about every function. After an edit only the changed functions are parsed and checked again; all
others take part with their declaration. When that is not exact, the full check runs.

| File | Task |
|---|---|
| `store.rs` | the file: load, save, which one follows which build |
| `state.rs`, `codec.rs` | what is in it, and its bytes |
| `split.rs`, `tokens.rs`, `names.rs` | a module in declarations; which names a function mentions |
| `carried.rs` | attributes that pass a `static` or `const` and reach a later declaration |
| `edit.rs`, `moves.rs` | which functions changed; which lines moved |
| `plan.rs` | which functions must be checked again, or why a full check is needed |
| `view.rs`, `session.rs`, `cycles.rs`, `instance.rs` | the reduced program the checker sees |
| `driver.rs` | rounds, until no further function is touched |
| `edited.rs` | the way in for `main.rs`: `answer` (check), `translate` and `accept` (build, `../rebuild/`) |
| `renewed.rs` | the functions of an edit as FIR |
| `warnings.rs`, `verify.rs` | the warnings of unchanged functions; comparison with the full check |

`FIRN_RECHECK_VERIFY=1` compares every answer with the full check, `FIRN_CACHE_LOG=1` names the reason of a full check.
Tests: `cargo test recheck`, `bash tools/check/run.sh` (random edits against the full check).
