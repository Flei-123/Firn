# lib/async

The event loop, what runs on it, and the runtime of `async fn`. User documentation: `docs/ASYNC.md`.

| file | what |
|---|---|
| `loop.fi` | descriptors, timers, deferred calls, wake-up |
| `fut.fi` | `Fut[T]`, `block_on`, `sleep`, `race`/`join`/`join_all`/`timeout`: what programs import |
| `coro.fi` | the coroutine and cancel protocol; called by the code the compilers generate |
| `group.fi` | waiting for several futures at once |
| `ambient.fi` | the per-thread loop and running coroutine |
| `stream.fi`, `ahttp.fi`, `wsc.fi`, `adns.fi`, `post.fi` | TCP/TLS streams, HTTP, WebSocket, DNS, threads |
| `fnpin.fi` | keeps closures given as callbacks alive |

Callers of the async runtime: `compiler/src/asyncfn/`, `lib/firnc1/async*.fi`.
Tests: `tests/2120`-`2126`, `2867`-`2894`, `6770`-`7190`, `7660`-`7662`, `tests/neg/async_*.fi`.
