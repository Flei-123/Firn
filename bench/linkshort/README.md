# bench/linkshort

The link shortener of [raniellimontagna/blood-bench](https://github.com/raniellimontagna/blood-bench)
(Blood, Rattle, Rust, Go, Node) in Firn: `http.server` and `db.sqlite`, no C library.

- `api.fi <port> <db> [shared] [nosync]`: the server. `shared` lets several processes listen on one port.
- `results-20270102.json`: 6 rounds of 2 s against the Rust version, interleaved on the same cores, on a
  machine under load 100. Compare the CPU time per request (`us`), not the requests per second.

To run it: clone blood-bench, add the binary to `LANGS` in `api/lib.mjs`, then `node test.mjs` (46 checks)
and `node bench.mjs`.

Comparison with Blood, Rust and Rattle on one machine: [compare](compare/README.md).

Differences to the other versions: lib/db has no WAL (every commit writes a rollback journal) and no
`RETURNING` (the redirect is an UPDATE and a SELECT).
