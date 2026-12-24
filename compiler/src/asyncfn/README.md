# asyncfn

`async fn` / `.await` (docs/ASYNC.md). The body is checked and lowered like any
other function; afterwards the locals move to the heap and every await becomes a
return with a way back in.

| file | task | hooked in from |
|---|---|---|
| `mod.rs` | parse-time rules: `Fut[T]`, the signature, `async fn main`, where `.await` may stand | `parser.rs`, `impls.rs` |
| `check.rs` | types: what a body returns, what `.await` yields | `sema.rs` |
| `lower.rs` | the await itself, including the way out when cancelled | `lower.rs`, `main.rs` |
| `split.rs` | the pass on FIR: frame on the heap, suspend points, stub and resume function | `main.rs` |

Runtime: `lib/async/coro.fi`. firnc1 counterpart: `lib/firnc1/async*.fi`.
Tests: `tests/766*`, `tests/767*`, `tests/6770`, `6773`, `6798`, `7190`,
`tests/neg/async_await_*.fi`, `tools/langprobe/async.probe`.
