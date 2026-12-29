# lib/db

SQLite-compatible database engine in Firn (same file format). Documentation: `docs/DB.md`.

Entry point for callers: `db.sqlite` (`db_open`, `db_exec`, `db_prepare`, `stmt_step`).

| files | what |
|---|---|
| `vfsos*.fi`, `pager.fi` | file access, page cache, journal, transactions |
| `btree.fi`, `record.fi` | table and index trees, record format |
| `sqllex.fi`, `sqlparse.fi`, `sqlast.fi` | SQL text to tree |
| `select.fi`, `plan.fi`, `rowset.fi` | queries, access paths, sorting |
| `ordscan.fi`, `revscan.fi` | ORDER BY from the scan order, backward walks |
| `dml.fi`, `ddl.fi`, `idxbuild.fi` | writes, schema, index build |

Tests: `tools/db/run.sh` (differential against SQLite), `tests/216*_db_*.fi`.
