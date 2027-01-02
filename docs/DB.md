# lib/db -- an embedded SQL database that is a SQLite file

`lib/db/` is a database engine written in Firn (no libc, no SQLite). It reads
and writes **real SQLite 3 files**: SQLite opens what this library wrote, this
library opens what SQLite wrote, and a process killed in the middle of a commit
leaves a journal that either one rolls back. Written for the FleiLauncher
(search cache, play history); useful for any Firn program that wants tables,
indexes and transactions in one file.

```firn
import db.dbcore as dc
import db.sqlite as sq

let d: *mut dc.Db = sq.db_open("cache.db", sq.OPEN_CREATE) catch | e | (0 as *mut dc.Db)
sq.db_exec(d, "CREATE TABLE IF NOT EXISTS t(id INTEGER PRIMARY KEY, name TEXT)") catch false
let st: *mut dc.Stmt = sq.db_prepare(d, "INSERT INTO t(name) VALUES (?1)") catch | e | (0 as *mut dc.Stmt)
sq.stmt_bind_text(st, 1, "x") catch false
sq.stmt_step(st) catch false            // true = a row, false = done
sq.stmt_finalize(st)
sq.db_close(d)
```

Two programs show it in use, both self-checking: `examples/db_modrinth_cache.fi`
(search answers with a time to live, UPSERT, LIKE search over mods, an injection
attempt that stays text) and `examples/db_game_history.fi` (instances, sessions,
events: joins, GROUP BY, `strftime`, a session recorded in one transaction,
rollback, a run that never ended).

## The decision: (a) the SQLite file format, not (b) an own key-value store

| | (a) SQLite-compatible | (b) own transactional KV/document store |
|---|---|---|
| work | large: pager, journal, B-trees, record format, SQL parser, planner, expressions | small: a log-structured or B-tree store, an API |
| proof | **a second implementation nobody here wrote**: Python's `sqlite3` reads and writes the same files; every claim can be checked bit for bit, in both directions | only our own tests |
| tools | every SQLite tool opens the file (`sqlite3` CLI, DB Browser, Python, backups) | none |
| risk | SQL semantics are huge (affinity, collation, NULL rules, dates) | none |
| fit | a launcher's data is relational (instances -> sessions -> events, mods -> versions) | fits a cache, not a history with queries |

(a) was chosen because it is the only choice with an **independent judge**:
the format has a reference implementation, and the interesting bugs (a page
that SQLite's `integrity_check` calls corrupt, a comparison that sorts
differently) are found by it, not by us. It cost about 20,000 lines. The
price is a **subset** of SQL (below) and speed (below); the format itself is
complete for what is supported.

## What is supported

SQL (the parser says `Unsupported` with the word for anything else):

- `SELECT` with `DISTINCT`, `WHERE`, `GROUP BY`, `HAVING`, `ORDER BY` (`NULLS FIRST/LAST`),
  `LIMIT/OFFSET`, `UNION [ALL]`/`INTERSECT`/`EXCEPT`, sub-selects (scalar, `IN`, `EXISTS`,
  correlated, in `FROM`), joins: comma, `[INNER|CROSS|LEFT] JOIN ... ON/USING` (up to 8 tables).
- `INSERT` (`VALUES` lists, `SELECT`, `DEFAULT VALUES`, `OR REPLACE/IGNORE/...`, `ON CONFLICT ... DO NOTHING / DO UPDATE`), `REPLACE`, `UPDATE`, `DELETE`, each with an optional `RETURNING` list. As in SQLite all changes happen in the first `stmt_step`, then the rows come out (in autocommit mode after the commit).
- `CREATE TABLE` (column and table constraints: `PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `DEFAULT`, `CHECK`, `REFERENCES` parsed), `CREATE [UNIQUE] INDEX`, `DROP TABLE/INDEX`, `ALTER TABLE ... ADD COLUMN`, `AUTOINCREMENT`.
- `BEGIN [DEFERRED|IMMEDIATE|EXCLUSIVE]`, `COMMIT`, `ROLLBACK`; a failed statement inside a transaction is undone alone (statement savepoint).
- `PRAGMA` user_version, application_id, schema_version, page_size, page_count, freelist_count, table_info, index_list, index_info, integrity_check, synchronous, busy_timeout, journal_mode (`delete` or `wal`), wal_checkpoint, wal_autocheckpoint, foreign_keys (accepted, not enforced), encoding.
- Values `INTEGER`, `REAL`, `TEXT`, `BLOB`, `NULL`, SQLite's type affinity and comparison rules, collations BINARY/NOCASE/RTRIM (in expressions and `ORDER BY`), parameters `?`, `?N`, `:name`, `@name`, `$name`.
- About 45 functions: `abs, length, substr, instr, replace, trim/ltrim/rtrim, upper, lower, like, glob, coalesce, ifnull, nullif, iif, min, max, typeof, round, printf/format, hex, unhex, quote, char, unicode, zeroblob, randomblob, random, changes, last_insert_rowid, sqlite_version`, `CAST`, aggregates `count, sum, total, avg, min, max, group_concat`, and the **date and time functions** (`date, time, datetime, julianday, strftime, unixepoch`, modifiers, `CURRENT_TIMESTAMP`). `upper/lower` fold ASCII only, like SQLite without ICU.

Programming interface (`lib/db/sqlite.fi`): `db_open(path, flags)`, `db_close`,
`db_exec`, `db_prepare`, `stmt_step/reset/finalize`, `stmt_bind_null/int/real/text/blob`,
`stmt_clear_bindings`, `stmt_param_count`, `stmt_column_count/name/type/int/real/text/blob/is_null`,
`db_last_insert_rowid`, `db_changes`, `db_total_changes`, `db_begin/commit/rollback`,
`db_set_busy_timeout`, `db_set_synchronous`, `db_set_cache_pages`, `db_query_int/text/all`,
`last_error_message`. Every function answers `DbError!T` (`Busy, Locked, Io, Corrupt, NotADb,
Unsupported, Full, ReadOnly, TooBig, NoMemory, Misuse, Constraint, Syntax, NoSuchTable,
NoSuchColumn, Exists, Range, Sql`), and `last_error_message()` has SQLite's wording
("UNIQUE constraint failed: t.id", "no such table: t").

## Journal modes

The default is the rollback journal (`journal_mode = DELETE`). `PRAGMA journal_mode = WAL`
switches a file to SQLite's write-ahead log: `-wal` and `-shm` in SQLite's format and with
its locking protocol, so readers run beside one writer, also across processes and beside
SQLite itself. The mode is a property of the file; switching back works in both directions.

- **Durability** means what it means in SQLite. `synchronous = FULL` (default) syncs the log
  at every commit. `NORMAL` syncs at checkpoints: a commit survives a killed process, the
  last commits can be lost in a power cut, the file stays intact. `OFF` never syncs.
- **Checkpoint:** automatic after 1,000 pages in the log (`PRAGMA wal_autocheckpoint = N`,
  0 switches it off), by hand with `PRAGMA wal_checkpoint[(passive|full|restart|truncate)]`,
  and by the last connection that closes (which then removes `-wal` and `-shm`).
- **Recovery:** the first process to open the log reads it up to the last frame with a valid
  checksum that commits a transaction; everything after that is ignored.
- Other journal modes (`TRUNCATE`, `PERSIST`, `MEMORY`, `OFF`) are not implemented: the
  PRAGMA answers the mode in force.

## Group commit

A server that handles many requests per round puts their writes into one transaction:

```firn
sq.db_batch_begin(d) catch false       // takes no lock yet
// ... any number of statements; a failing one undoes only itself ...
let durable: bool = sq.db_batch_commit(d) catch false
// only now send the replies; false: NONE of the batch's writes happened
```

The write lock is taken by the first write of the batch, so a round that only reads costs
nothing extra. `BEGIN`, `COMMIT` and `ROLLBACK` are refused inside a batch;
`db_batch_rollback` drops it. If a statement fails in a way that may have left half a row
(disk full, I/O, no memory) the whole batch is rolled back and `db_batch_commit` says so.

## What is not supported (honest list)

- **WAL needs shared memory:** on Windows `journal_mode = WAL` and opening a file in WAL mode answer `Unsupported`.
- **UTF-8 text only.** A UTF-16 file answers `Unsupported`.
- **Auto-vacuum files are read-only here**; every write answers `Unsupported`.
- Not parsed: `WITH`/recursive queries, window functions, `RIGHT/FULL/NATURAL JOIN`, parenthesized joins, `UPDATE ... FROM`, `UPDATE/DELETE ... ORDER BY/LIMIT`, generated columns, `WITHOUT ROWID`, `CREATE VIEW/TRIGGER/VIRTUAL TABLE`, partial and expression indexes, `ATTACH`, `VACUUM`, `ALTER TABLE ... RENAME / DROP COLUMN`, `CREATE TABLE ... AS SELECT`, `MATCH/REGEXP`.
- A file that already **has views** is fine (tables work; a query on the view says "no such table"). A file that **has triggers** can be read, but every write answers `Unsupported` (a trigger that does not fire would corrupt the meaning).
- Indexes and `UNIQUE`/`PRIMARY KEY` on a column with `COLLATE NOCASE/RTRIM`: `Unsupported`.
- Foreign keys are parsed and stored, not enforced.
- **One connection per file per process on POSIX** (the OS drops all `flock`-style locks of a file when one descriptor closes; open it once and share the handle). Other processes, and SQLite itself, are fine.
- Limits: 2,000 columns per table, 16 indexes per table, 32 columns per index, 8 tables per join, 16 aggregates per query, 16 arguments per function, a statement of at most 1,000,000 bytes, `zeroblob`/`randomblob` of at most 10^9 bytes, 2^30 - 1 pages (`DbError::Full` beyond), a B-tree depth of 20 (a deeper file is `Corrupt`), page sizes 512 to 65,536.
- **Speed**: far slower than C SQLite (table below). It is a cache and a history store, not a data warehouse.
- **Real Windows is untested** (see below); the Windows build runs under Wine.

## Safety

- **Crash safety.** The commit order is the journal's: old pages to the journal, sync, the record count in the journal header, sync, `EXCLUSIVE`, the changed pages into the file, sync, delete the journal (this is the moment of the commit), sync the directory. `tools/db/check_crash.py` kills the process (SIGKILL, in the middle of a page write when the event is a write) at **every** commit event, and from outside (`kill -9` at random moments of a long run); after each kill **SQLite and lib/db** open the file, roll the hot journal back, and the invariants hold (money conserved, log counts, `integrity_check` ok).
- **Crash safety in WAL mode.** `check_crash.py <probe> wal` kills at every commit and checkpoint event and from outside; `check_wal.py` runs lib/db beside a live SQLite in both directions (snapshots, writer exclusion, checkpoints, mode switches); `check_wal_damage.py` damages logs (flipped bytes, cut, appended, frames zeroed or swapped, header fields) and demands that lib/db reads exactly the committed prefix SQLite reads.
- **Hostile files.** `tools/db/check_hostile.py` damages valid SQLite files (flipped bytes, pages overwritten with random data or with other pages -- cycles, header fields set to extremes, cell pointers pointed anywhere, truncated and extended files, page numbers out of range) and runs reads **and writes** on them: no signal, no arithmetic trap, no hang, no big memory. The answer is an error or an answer, never a crash. Every page read is bounds-checked; cell offsets, overflow chains (cycle detection), freelists and tree depth are limited.
- **Size limits** as above; memory is bounded by the page cache (`db_set_cache_pages`, default 1,000 pages) plus per-statement arenas.
- **One writer.** Locks are the byte ranges SQLite's unix VFS uses (`SHARED`, `RESERVED`, `PENDING`, `EXCLUSIVE` at `0x40000000`): lib/db and SQLite exclude each other in both directions (`tools/db/check_lock.py`: SQLite and lib/db processes on one file, writers racing, no lost update, no deadlock). Windows uses `LockFileEx`/`UnlockFileEx` (`lib/db/vfsos.windows.fi`; four imports added to `compiler/src/win.rs`: `LockFileEx`, `UnlockFileEx`, `SetEndOfFile`, `SetFilePointerEx`). `db_set_busy_timeout` retries a busy lock (default 2,000 ms).

## Benchmarks

### Single statements against SQLite in C (r1881, 2027-01-02)

`tools/db/linkbench.py` runs the three statements of the link shortener (`INSERT`,
`UPDATE ... RETURNING`, `SELECT`) through `linkbench.fi` and `linkbench_sqlite.c` with the same
journal mode and `synchronous` setting. Batch 1 is one transaction per statement, batch 64 is one
transaction per 64 statements (group commit). SQLite 3.40.1, host load about 90 on 64 cores, so CPU
times are noisy; instruction counts (callgrind) do not depend on the load. `C/firn` above 1 means
lib/db needs less than SQLite.

Without fsync in the measured path (`synchronous` OFF or, in WAL, NORMAL), database in `/dev/shm`:

| op:journal:sync:batch | lib/db µs | SQLite µs | C/firn | lib/db instr. | SQLite instr. |
|---|---:|---:|---:|---:|---:|
| insert:wal:normal:1 | 36.6 | 43.9 | 1.20 | 51,482 | 27,245 |
| insert:wal:normal:64 | 16.0 | 13.8 | 0.86 | 38,863 | 15,513 |
| redirect:wal:normal:1 | 29.7 | 35.4 | 1.19 | 38,442 | 40,725 |
| redirect:wal:normal:64 | 21.1 | 49.6 | 2.35 | 40,994 | 39,509 |
| select:wal:normal:1 | 8.7 | 10.9 | 1.26 | 16,422 | 10,124 |
| select:wal:normal:64 | 4.9 | 4.7 | 0.96 | 16,159 | 8,263 |
| insert:delete:off:1 | 118.0 | 174.0 | 1.47 | 49,022 | 18,698 |
| insert:delete:off:64 | 23.1 | 23.5 | 1.02 | 35,810 | 11,681 |
| redirect:delete:off:1 | 112.0 | 178.1 | 1.59 | 41,019 | 38,127 |
| redirect:delete:off:64 | 26.6 | 37.7 | 1.41 | 37,391 | 33,095 |
| select:delete:off:1 | 18.1 | 28.3 | 1.56 | 17,111 | 9,966 |
| select:delete:off:64 | 5.7 | 5.0 | 0.87 | 16,168 | 8,252 |

With `synchronous` FULL on a real disk (150 statements, CPU time only):

| op:journal:sync:batch | lib/db µs | SQLite µs | C/firn |
|---|---:|---:|---:|
| insert:wal:full:1 | 508 | 647 | 1.27 |
| insert:wal:full:64 | 27.7 | 38.4 | 1.38 |
| redirect:wal:full:1 | 538 | 673 | 1.25 |
| redirect:wal:full:64 | 35.6 | 70.3 | 1.97 |
| insert:delete:full:1 | 1,771 | 2,024 | 1.14 |
| insert:delete:full:64 | 70.9 | 75.6 | 1.07 |
| redirect:delete:full:1 | 1,280 | 1,256 | 0.98 |
| redirect:delete:full:64 | 83.0 | 244 | 2.94 |

What this does and does not say:

- Writes need the same CPU time as SQLite or less, except batched `INSERT` in WAL mode. The gain
  comes from fewer and cheaper system calls, not from less work: `INSERT` still runs 1.9 to 3
  times and `SELECT` 1.6 to 2 times the instructions of SQLite.
- Reads are **not** 1.5 times as fast as SQLite: 1.26 to 1.56 alone, about 0.9 in a batch. Alone,
  both pay the same two `fcntl` calls; in a batch only the executor counts.
- What is left: record comparison and B-tree descent, page splits on insert, WAL checksum and page
  copies, and no inlining across modules in the compiler.

### Bulk work (older)

Update 29.12. (r1113), ratio lib/db : SQLite, median of 3 alternating runs on a loaded host,
two such series: 1,000,000 inserts 1.5-1.6 x (before: 7.6 x), 100,000 inserts 1.6-1.8 x,
`CREATE INDEX` on 1,000,000 rows 2.4-4.2 x (before: 10.4 x), `DELETE` of 33,000 rows
5.3-5.5 x, `ORDER BY b, id LIMIT 100000` 5-6 x (before: 272 x, it sorted). Index builds sort
their keys first and append (`idxbuild.fi`); `ORDER BY` streams from the rowid or an index
where possible (`ordscan.fi`). The table below is the older measurement.

Measured on this server (20 cores, load about 12 from other work, so absolute numbers are noisy;
the **ratio** is what matters). Both columns do the same work through prepared statements: Firn
`release-fast` build of `tools/db/bench.fi`, and `tools/db/bench_sqlite.c` against the system
`libsqlite3` (3.40.1, `gcc -O2`). Milliseconds, one run.

| work | lib/db | SQLite | ratio |
|---|---:|---:|---:|
| 100,000 inserts, one transaction (3 columns, one index) | 1,066 | 282 | 3.8 x |
| 1,000,000 inserts, one transaction (no index) | 9,012 | 1,556 | 5.8 x |
| 10,000 inserts, each its own transaction, no fsync | 3,650 | 1,480 | 2.5 x |
| 200 inserts, each its own transaction, with fsync | 1,281 | 794 | 1.6 x |
| scan of 1,000,000 rows: `count(*) WHERE a = 7 AND b > 100` | 1,202 | 66 | 18 x |
| scan of 1,000,000 rows: `sum(a * b)` | 1,902 | 160 | 12 x |
| scan of 1,000,000 rows: text compare and `id % 3` | 2,688 | 171 | 16 x |
| 500,000 rows through `stmt_step` | 1,466 | 176 | 8 x |
| `CREATE INDEX` on 1,000,000 rows (two indexes, the second timed) | 8,763 | 633 | 14 x |
| 100,000 lookups by rowid | 2,594 | 1,625 | 1.6 x |
| 2,000 lookups through an index, 1,000 rows each | 9,740 | 176 | 55 x |
| `ORDER BY b, id LIMIT 100000` of 1,000,000 rows | 9,236 | 13 | (SQLite walks an index; lib/db sorts) |
| `GROUP BY` of 1,000,000 rows | 7,561 | 2,484 | 3 x |
| `UPDATE` of 50,000 rows with an index | 2,646 | 212 | 12 x |
| `DELETE` of 33,000 rows with an index | 1,399 | 115 | 12 x |
| file size of the insert test | 11,448 pages | 10,708 pages | 1.07 x |

Reading it honestly:

- **Where it is close**: commits (fsync dominates), single lookups by rowid, grouping.
- **Where it is far**: index range reads (55 x), scans (12 to 18 x), `UPDATE`/`DELETE` with an index (12 x). Inserts were made 2 to 4 x faster (r1065): the INSERT executor is built once per prepared statement and reused while the schema is unchanged, a fresh automatic rowid is not probed, the balancer sizes cells without a full parse and moves cell lists in bulk, integer keys compare without building values. About 31,000 instructions per insert now (was 67,000); the 100,000-row and 1,000,000-row rows above were measured at low and moderate host load, the others are from the older run.
- The `ORDER BY` row of the table predates the ordered scan (see the update above).
- Typical use stays comfortable: a launcher's cache of a few thousand rows is a few hundred milliseconds even when it is rebuilt, and an interactive query touches few pages. The results are identical to SQLite's (`check` line of the benchmark: the same aggregates); the files have the same size within 7 %.
- Open items for speed are in the roadmap: inlining of the B-tree primitives, a cached cursor path for sequential inserts.

## Tests

| test | what | result |
|---|---|---|
| `tests/2160_db_btree.fi` | pager and B-trees: tables and indexes, overflow chains, balancing, freelist, cache spills, statement savepoints | in every build level and on AArch64 |
| `tests/2161_db_sql.fi` | SQL end to end: DDL, DML, joins, aggregates, sub-selects, upsert, transactions | same |
| `tests/2162_db_expr.fi` | values, affinity, comparison, functions, dates | same |
| `tests/2164_db_readsqlite.fi` | `tests/data/db/sample.db` (made by SQLite: page size 512, overflow, indexes, `user_version` 42) read by lib/db | same |
| `tests/2165_db_api.fi` | the programming interface: binding of every type, reset and reuse, errors, read-only, reopen | same |
| `tests/2166_db_group_commit.fi` | group commit and reused `RETURNING` statements, in both journal modes | run on x86_64 Linux |
| `examples/db_modrinth_cache.fi`, `examples/db_game_history.fi` | the two applications, 20 and 17 self-checks | same |
| `tools/db/run.sh` (section 82 of `test.sh`) | held against Python's `sqlite3` (SQLite 3.40.1): `check_parse.py` (parser accepts and refuses like SQLite), `check_expr.py` (constant expressions bit for bit, including dates), `check_bt.py`, `check_idx.py` (trees edited by lib/db are read by SQLite), `check_select.py` (183 queries), `check_dml.py` (statements, 1,525 in the random workload, files read both ways), `check_crash.py` (both journal modes), `check_lock.py`, `check_returning.py` (`INSERT`, upsert and `UPDATE`; `DELETE ... RETURNING` has no test yet), `check_wal.py`, `check_wal_damage.py`, `check_hostile.py`; then the same programs built for `x86_64-windows` and run under Wine | parser 70 statements, expressions 25,842, SELECT 183: **0 differences**; DML 0 differences; crashes, rollback journal: 14 deterministic points, 22 kills inside a commit larger than the cache, 21 random `kill -9`; WAL: 11 points, 14 kills, 19 random; every file consistent afterwards; `RETURNING`: 31 statements, 0 failures; 200 damaged logs, 0 differences; locks: no update lost (360 = 180 + 180); damaged files: 1,500, **0 crashes/panics/hangs** (1,014 answered an error); Wine: SELECT, DML, crash points, 150 damaged files, all clean |

Reproduce: `bash tools/db/run.sh` (`quick` for fewer hostile files and no Windows build); the
benchmark: `firnc --opt-level=release-fast -o bench tools/db/bench.fi && ./bench <dir>` and
`gcc -O2 tools/db/bench_sqlite.c libsqlite3.so.0 -o bench_sqlite && ./bench_sqlite <dir>`.

## Windows

`vfsos.windows.fi` is picked by the module twin mechanism (`import db.vfsos` on
`--target=x86_64-windows`): same names, `CreateFileW`/`ReadFile`/`WriteFile`/`FlushFileBuffers`/
`LockFileEx`. The whole SQL suite, the crash points and the hostile files run on it under Wine.
**Real Windows has not run it** (the development machine cannot reach one). Things Wine cannot
show: the behaviour of a virus scanner holding a fresh file, `LockFileEx` semantics between two
real processes of different users, the effect of `FlushFileBuffers` on a real disk. A test kit
(`bash tools/db/winkit.sh windows out.zip`) packs the probe program and the checks (Python 3 is the only need on the PC); the Linux build of the kit was run and passes, the Windows one is waiting for a PC.

## Where things are

| file | what |
|---|---|
| `lib/db/vfsos.fi`, `vfsos.windows.fi` | open/read/write/sync/truncate/locks, shared memory |
| `lib/db/pager.fi` | transactions over the cache, in both journal modes |
| `lib/db/pagecache.fi`, `pagealloc.fi`, `dbheader.fi`, `dblock.fi` | page frames, freelist, file header, file locks |
| `lib/db/journal.fi`, `stmtjournal.fi` | rollback journal, statement savepoints |
| `lib/db/wal*.fi`, `journalmode.fi` | write-ahead log, wal-index, recovery, checkpoint, mode PRAGMAs |
| `lib/db/txn.fi` | BEGIN/COMMIT, group commit, the transaction of a writing statement |
| `lib/db/btree.fi`, `record.fi` | B-trees (table and index), the record format |
| `lib/db/sqllex.fi`, `sqlparse.fi`, `sqlast.fi` | text to tree |
| `lib/db/expr.fi`, `value.fi`, `datetime.fi` | expressions, affinity and comparison, dates |
| `lib/db/plan.fi`, `select.fi`, `rowset.fi` | access paths, joins, sort and group |
| `lib/db/dml*.fi`, `returning.fi` | INSERT, UPDATE, DELETE, upsert, the RETURNING clause |
| `lib/db/ddl.fi`, `pragma.fi`, `schema.fi`, `dbcore.fi` | schema, PRAGMAs, the connection |
| `lib/db/sqlite.fi` | the public interface |
| `tools/db/` | the checks against SQLite, the benchmark, the profiler script |
