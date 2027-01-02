# lib/http

The HTTP server: HTTP/1.1, HTTP/2, WebSocket, Server-Sent Events, TLS 1.3.
Entry point: `server.fi` (its header is the manual). Callers: `lib/webfw`,
`lib/auth/oauth.fi`, `bench/linkshort`, examples.

| file | job |
|---|---|
| `hs_types.fi` | the shared types and small text helpers |
| `hs_app.fi` | building an App: routes, settings, pairing, TLS, binding, `stop` |
| `hs_loop.fi` | one round on `lib/async/loop.fi`, serving, closing, idle timers |
| `hs_threads.fi` | `serve_threads`: one App and loop per worker |
| `hs_conn.fi` | connection slots: accept, settle after use, close |
| `hs_read.fi` | one read per ready connection |
| `hs_parse.fi`, `hs_scan.fi` | request head in one pass, chunked coding |
| `hs_http.fi` | HTTP/1.1 requests, routing |
| `hs_reply.fi` | replies and request accessors, `hold` |
| `hs_wire.fi` | every octet out: batching, TLS, limits |
| `hs_queue.fi`, `hs_round.fi` | held replies and the round-end callback |
| `hs_ws.fi` | WebSocket and SSE |
| `hs_h2*.fi` | HTTP/2 (docs/HTTP2.md) |

Rules: output goes through `hs_wire` (`conn_send`), never to the socket
directly -- otherwise it can overtake a held reply. A connection that was
written to is marked dirty and settled at the end of the round.

Tests: `tools/http/run.sh` (HTTP/1.1, WebSocket client, held replies and
workers), `tools/h2/run.sh` (HTTP/2 over TLS and h2c).
Measurement: `bench/linkshort/compare`.
