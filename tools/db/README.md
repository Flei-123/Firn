# tools/db

Checks and benchmark for `lib/db`.

- `run.sh`: the gate (section of `test.sh`): `check_*.py` compare with Python's `sqlite3`,
  `*_probe.fi` are the programs they drive; `order_probe.fi` fails if an indexed
  `ORDER BY ... LIMIT` sorts.
- `bench.fi` / `bench_sqlite.c`: the same workload on lib/db and SQLite; compare ratios.
- `prof.py`: callgrind output with Firn function names.
