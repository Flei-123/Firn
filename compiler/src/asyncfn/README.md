# asyncfn

Lowers `async fn` / `.await` to a state machine written as Firn source
(docs/ASYNC.md). Entry: `expand`, called by the parser at the end of a module.

| file | task |
|---|---|
| `cfg.rs` | cuts a body into states at awaits, jumps and control flow |
| `hoist.rs` | nested awaits become temporaries in front of their statement |
| `sigs.rs` | result types an await can be inferred from |
| `gen.rs` | the generated source: frame, entry, driver, state functions |
| `splice.rs` | moves the user's syntax trees into the generated functions |

The firnc1 counterpart is `lib/firnc1/async*.fi`. Tests: `tests/6770`,
`6773`, `6798`, `7190`, `tests/neg/async_await_*.fi`.
