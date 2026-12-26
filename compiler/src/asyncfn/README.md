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

Outside this folder: `escape.rs` and `closure_escape.rs` treat the arguments of
an `async fn` as kept (the future holds them).

Runtime: `lib/async/coro.fi`. firnc1 counterpart: `lib/firnc1/asyncfn.fi`
(parse-time rules), `asynctype.fi` (types), `asynclower.fi` (the await),
`asyncsplit.fi` with `firedit.fi` and `firlive.fi` (the FIR pass).
Tests: `tests/766*`, `tests/6770`, `6773`, `6798`, `7051`, `7190`,
`tests/neg/async_*.fi`, `tools/langprobe/async.probe`.
