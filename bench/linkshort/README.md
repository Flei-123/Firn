# bench/linkshort

The link shortener of [raniellimontagna/blood-bench](https://github.com/raniellimontagna/blood-bench)
(Blood, Rattle, Rust, Go, Node) in Firn: `http.server` and `db.sqlite`, no C library.

- `api.fi <port> <db> [shared]`: the server (build with `--unsafe=warn`). `shared` lets several processes
  listen on one port. The database runs in WAL mode with `synchronous = NORMAL`, as the other versions.
- `results-20270102.json`: 6 rounds of 2 s against the Rust version, interleaved on the same cores, on a
  machine under load 100. Compare the CPU time per request (`us`), not the requests per second.

To run it: clone blood-bench, add the binary to `LANGS` in `api/lib.mjs`, then `node test.mjs` (46 checks)
and `node bench.mjs`.

`results-20270102.json` was measured BEFORE lib/db had WAL and `RETURNING` (rollback journal, no fsync,
redirect as UPDATE plus SELECT). Database cost per statement against SQLite in C: `tools/db/linkbench.py`.
