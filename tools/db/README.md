# tools/db

Checks and benchmark for `lib/db`.

- `run.sh`: the gate (section of `test.sh`): `check_*.py` compare with Python's `sqlite3`,
  `*_probe.fi` are the programs they drive; `order_probe.fi` fails if an indexed
  `ORDER BY ... LIMIT` sorts.
- `bench.fi` / `bench_sqlite.c`: the same workload on lib/db and SQLite; compare ratios.
- `linkbench.py` with `linkbench.fi` / `linkbench_sqlite.c`: CPU time and (callgrind) instructions
  per statement of the link shortener, per journal mode, sync level and batch size.
- `probe.py`: drives a `sql_probe` statement by statement (the WAL and RETURNING checks).
- `prof.py`: callgrind output with Firn function names, optionally minus a shorter run.
