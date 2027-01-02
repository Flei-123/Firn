#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/db/check_returning.py <sql_probe> -- the RETURNING clause of lib/db against SQLite:
# same statements, same rows (the order of RETURNING rows is arbitrary, so sorted), same
# column names, same table afterwards, errors on both sides or on neither.
# Covers INSERT (with upsert) and UPDATE.
import os
import sqlite3
import struct
import sys
import tempfile

from probe import Probe

SETUP = [
    "CREATE TABLE t(id INTEGER PRIMARY KEY, name TEXT UNIQUE, n INTEGER DEFAULT 7, r REAL)",
    "CREATE INDEX t_n ON t(n)",
    "CREATE TABLE other(k INTEGER, v TEXT)",
    "INSERT INTO other VALUES (1, 'side')",
    "INSERT INTO t(name, n, r) VALUES ('a', 1, 2), ('b', 2, 2.5), ('c', 3, NULL)",
]

CASES = [
    "INSERT INTO t(name) VALUES ('d') RETURNING *",
    "INSERT INTO t(name, n) VALUES ('e', 5), ('f', 6) RETURNING id, name AS who, n*10, t.n, rowid AS rid",
    # (no '|' in a column name: the probe separates names with it)
    "INSERT INTO t(name, r) VALUES ('g', 3) RETURNING r, typeof(r), id + 1, 'q''uote' || name AS q",
    "INSERT INTO t DEFAULT VALUES RETURNING *",
    "INSERT OR IGNORE INTO t(name) VALUES ('a'), ('h') RETURNING name",
    "INSERT OR REPLACE INTO t(id, name) VALUES (2, 'b2') RETURNING *",
    "INSERT INTO t(name, n) VALUES ('a', 100) ON CONFLICT(name) DO UPDATE SET n = n + excluded.n RETURNING *",
    "SELECT changes()",
    "INSERT INTO t(name) VALUES ('a') ON CONFLICT DO NOTHING RETURNING *",
    "INSERT INTO t(name) VALUES ('a') ON CONFLICT(name) DO UPDATE SET n = 0 WHERE n < 0 RETURNING *",
    "INSERT INTO t(name, n) VALUES ('i', 1), ('i', 2) ON CONFLICT(name) DO UPDATE SET n = excluded.n RETURNING id, n",
    "SELECT changes()",
    "INSERT INTO t(name, n) SELECT name || 'x', n FROM t WHERE n < 3 RETURNING name, n",
    "INSERT INTO t(name) VALUES ('j') RETURNING (SELECT v FROM other WHERE k = 1), name",
    "INSERT INTO t(name) VALUES ('k') RETURNING t.*",
    "UPDATE t SET n = n + 1 WHERE n >= 5 RETURNING id, name, n",
    "UPDATE t SET name = upper(name) WHERE id = 1 RETURNING *",
    "UPDATE t SET id = id + 100 WHERE name = 'c' RETURNING id, rowid AS rid, name",
    "UPDATE t SET n = 1 WHERE name = 'nobody' RETURNING *",
    "UPDATE OR IGNORE t SET name = 'A' WHERE id IN (1, 3, 4) RETURNING id, name",
    # errors: nothing of the statement may stay
    "INSERT INTO t(name) VALUES ('m') RETURNING count(*)",
    "INSERT INTO t(name) VALUES ('m') RETURNING excluded.name",
    "INSERT INTO t(name) VALUES ('m') RETURNING nothing",
    "BEGIN",
    "INSERT INTO t(name) VALUES ('kept') RETURNING name",
    "INSERT INTO t(name) VALUES ('m'), ('kept') RETURNING name",
    "INSERT INTO t(name) VALUES ('single') RETURNING abs(-9223372036854775807 - 1)",
    "SELECT name FROM t WHERE name IN ('m', 'kept', 'single')",
    "COMMIT",
    "SELECT * FROM t",
    "PRAGMA integrity_check",
]


def key(row):
    return tuple(repr(v) for v in row)


def real_from_bits(v):
    """The probe prints reals as the 16 hex digits of their bits."""
    if isinstance(v, str) and len(v) == 16 and all(c in "0123456789abcdef" for c in v):
        return struct.unpack(">d", bytes.fromhex(v))[0]
    return v


def expected(connection, sql):
    """SQLite's column names and sorted rows, or None for an error."""
    try:
        cursor = connection.execute(sql)
        rows = cursor.fetchall()
    except (sqlite3.Error, OverflowError):
        return None
    names = [d[0] for d in cursor.description] if rows else []
    return names, sorted(rows, key=key)


def actual(probe, sql):
    rows, failure = probe.send(sql)
    if failure:
        return None
    rows = [tuple(real_from_bits(v) for v in row) for row in rows]
    return probe.columns, sorted(rows, key=key)


def main():
    binary = os.path.abspath(sys.argv[1])
    failures = []
    with tempfile.TemporaryDirectory() as d:
        mine = os.path.join(d, "mine.db")
        probe = Probe(binary, mine)
        probe.send(".names")
        theirs = sqlite3.connect(os.path.join(d, "theirs.db"), isolation_level=None)
        for sql in SETUP:
            probe.run(sql)
            theirs.execute(sql)
        for sql in CASES:
            want, got = expected(theirs, sql), actual(probe, sql)
            if want != got:
                failures.append(sql)
                print(f"FAIL {sql}\n  sqlite: {want}\n  lib/db: {got}")
        probe.close()
        theirs.close()
        # the file lib/db wrote, read by SQLite
        check = sqlite3.connect(mine)
        if check.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            failures.append("integrity of the written file")
        check.close()
    print(f"RETURNING vs SQLite: {len(CASES)} statements, {len(failures)} failures")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
