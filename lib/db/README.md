# lib/db

SQLite-compatible database engine in Firn (same file format). Documentation: `docs/DB.md`.

Entry point for callers: `db.sqlite` (`db_open`, `db_exec`, `db_prepare`, `stmt_step`, `db_batch_begin/commit`).

| files | what |
|---|---|
| `vfsos*.fi`, `dblock.fi`, `dbheader.fi` | file access and shared memory, file locks, header |
| `pager.fi`, `pagecache.fi`, `pagealloc.fi` | transactions over the page cache, freelist |
| `journal.fi`, `stmtjournal.fi`, `pageset.fi`, `crashpoint.fi` | rollback journal, savepoints, crash test hooks |
| `wal*.fi`, `journalmode.fi` | write-ahead log: format, wal-index, recovery, checkpoint, mode PRAGMAs |
| `txn.fi` | BEGIN/COMMIT, group commit, transaction of a writing statement |
| `btree.fi`, `record.fi` | table and index trees, record format |
| `sqllex.fi`, `sqlparse.fi`, `sqlast.fi` | SQL text to tree |
| `select.fi`, `plan.fi`, `rowset.fi` | queries, access paths, sorting |
| `ordscan.fi`, `revscan.fi` | ORDER BY from the scan order, backward walks |
| `dml*.fi`, `returning.fi` | INSERT/UPDATE/DELETE (`dml.fi`: entry points and plans), upsert, RETURNING |
| `ddl.fi`, `pragma.fi`, `idxbuild.fi` | schema, PRAGMAs, index build |

Tests: `tools/db/run.sh` (differential against SQLite), `tests/216*_db_*.fi`.
