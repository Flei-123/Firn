#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""lib/db in WAL mode against SQLite on one file, both processes alive.

    check_wal.py <sql_probe binary>

The probe keeps running and takes statements on stdin; SQLite (Python's sqlite3) works
on the same -wal and -shm files in between: both directions, snapshots, one writer,
checkpoints, journal mode changes, and what is left after the last connection closes.
"""
import os
import shutil
import sqlite3
import sys
import tempfile

from probe import Probe

FAILURES = []


def check(name, got, want):
    if got != want:
        FAILURES.append(name)
        print(f"  FAIL {name}: got {got!r}, want {want!r}")


def connect(path):
    c = sqlite3.connect(path, isolation_level=None, timeout=5)
    c.execute("PRAGMA synchronous=NORMAL")
    return c


def one(c, sql):
    return c.execute(sql).fetchall()


def both_directions(probe_bin, path):
    p = Probe(probe_bin, path)
    check("switch to wal", p.rows("PRAGMA journal_mode=WAL"), [("wal",)])
    p.run("CREATE TABLE t(id INTEGER PRIMARY KEY, x TEXT, n INTEGER)")
    p.run("CREATE INDEX tx ON t(x)")
    c = connect(path)
    check("sqlite sees wal mode", one(c, "PRAGMA journal_mode"), [("wal",)])
    for i in range(300):
        p.run(f"INSERT INTO t(x, n) VALUES('firn-{i}', {i})")
        if i % 50 == 0:
            check(f"sqlite reads firn row {i}", one(c, f"SELECT n FROM t WHERE x='firn-{i}'"), [(i,)])
    for i in range(300):
        c.execute("INSERT INTO t(x, n) VALUES(?, ?)", (f"sqlite-{i}", i))
        if i % 50 == 0:
            check(f"firn reads sqlite row {i}", p.rows(f"SELECT n FROM t WHERE x='sqlite-{i}'"), [(i,)])
    check("count in firn", p.rows("SELECT count(*), sum(n) FROM t"), [(600, 89700)])
    check("count in sqlite", one(c, "SELECT count(*), sum(n) FROM t"), [(600, 89700)])
    check("integrity (sqlite)", one(c, "PRAGMA integrity_check"), [("ok",)])
    check("integrity (firn)", p.rows("PRAGMA integrity_check"), [("ok",)])
    c.close()
    p.close()
    check("log removed by the last close", [os.path.exists(path + s) for s in ("-wal", "-shm")], [False, False])


def snapshots(probe_bin, path):
    p = Probe(probe_bin, path)
    c = connect(path)
    p.run("BEGIN")
    before = p.rows("SELECT count(*) FROM t")
    c.execute("INSERT INTO t(x) VALUES('beside a firn reader')")
    check("firn reader keeps its snapshot", p.rows("SELECT count(*) FROM t"), before)
    check("stale snapshot cannot write", p.error("INSERT INTO t(x) VALUES('stale')"), "database is locked")
    p.run("COMMIT")
    check("firn sees it afterwards", p.rows("SELECT count(*) FROM t"), [(before[0][0] + 1,)])

    c.execute("BEGIN")
    seen = one(c, "SELECT count(*) FROM t")
    p.run("INSERT INTO t(x) VALUES('beside a sqlite reader')")
    check("sqlite reader keeps its snapshot", one(c, "SELECT count(*) FROM t"), seen)
    check("checkpoint is held back by the reader", p.rows("PRAGMA wal_checkpoint(PASSIVE)")[0][0], 0)
    check("sqlite snapshot survives the checkpoint", one(c, "SELECT count(*) FROM t"), seen)
    c.execute("COMMIT")

    # one writer at a time, in both directions
    p.run("BEGIN IMMEDIATE")
    c.execute("PRAGMA busy_timeout=0")
    try:
        c.execute("BEGIN IMMEDIATE")
        check("sqlite waits for the firn writer", "began", "locked")
        c.execute("ROLLBACK")
    except sqlite3.OperationalError as e:
        check("sqlite waits for the firn writer", str(e), "database is locked")
    p.run("COMMIT")
    c.execute("BEGIN IMMEDIATE")
    p.run(".busy 0")
    check("firn waits for the sqlite writer", p.error("BEGIN IMMEDIATE"), "database is locked")
    c.execute("COMMIT")
    p.run(".busy 2000")
    c.close()
    p.close()


def checkpoints(probe_bin, path):
    p = Probe(probe_bin, path)
    c = connect(path)
    for i in range(3000):
        p.run(f"INSERT INTO t(x, n) VALUES('{'y' * 200}', {i})")
    size = os.path.getsize(path + "-wal")
    check("automatic checkpoint keeps the log short", size < 1500 * 4120, True)
    busy, log, done = p.rows("PRAGMA wal_checkpoint(FULL)")[0]
    check("FULL checkpoint complete", (busy, log == done), (0, True))
    check("TRUNCATE empties the log", p.rows("PRAGMA wal_checkpoint(TRUNCATE)"), [(0, 0, 0)])
    check("log file is empty", os.path.getsize(path + "-wal"), 0)
    c.execute("INSERT INTO t(x) VALUES('after truncate')")
    check("firn reads the restarted log", p.rows("SELECT count(*) FROM t WHERE x='after truncate'"), [(1,)])
    p.run("INSERT INTO t(x) VALUES('after restart')")
    check("sqlite reads the restarted log", one(c, "SELECT count(*) FROM t WHERE x='after restart'"), [(1,)])
    # sqlite restarts the log under our feet
    check("sqlite truncate", one(c, "PRAGMA wal_checkpoint(TRUNCATE)"), [(0, 0, 0)])
    p.run("INSERT INTO t(x) VALUES('after sqlite truncate')")
    check("restart by sqlite", one(c, "SELECT count(*) FROM t WHERE x='after sqlite truncate'"), [(1,)])
    check("integrity after checkpoints", one(c, "PRAGMA integrity_check"), [("ok",)])
    c.close()
    p.close()


def big_transaction(probe_bin, path):
    """More pages than the cache: frames are written before the commit."""
    p = Probe(probe_bin, path)
    p.run("PRAGMA cache_size=64")
    c = connect(path)
    base = one(c, "SELECT count(*) FROM t")[0][0]
    for ending in ("ROLLBACK", "COMMIT"):
        p.run("BEGIN")
        for i in range(2000):
            p.run(f"INSERT INTO t(x) VALUES('{'z' * 500}{i}')")
        p.error("INSERT INTO t(id, x) VALUES(1, 'fails alone')")
        check(f"uncommitted frames stay private ({ending})", one(c, "SELECT count(*) FROM t"), [(base,)])
        check(f"writer sees its spilled pages ({ending})", p.rows("SELECT count(*) FROM t"), [(base + 2000,)])
        p.run(ending)
        want = base + (2000 if ending == "COMMIT" else 0)
        check(f"after {ending}", (p.rows("SELECT count(*) FROM t"), one(c, "SELECT count(*) FROM t")),
              ([(want,)], [(want,)]))
    check("integrity after spills", one(c, "PRAGMA integrity_check"), [("ok",)])
    c.close()
    p.close()


def switching(probe_bin, path):
    p = Probe(probe_bin, path)
    rows = p.rows("SELECT count(*) FROM t")
    other = connect(path)
    one(other, "SELECT count(*) FROM t")
    p.run(".busy 0")
    check("cannot leave wal beside another connection", p.error("PRAGMA journal_mode=DELETE"), "database is locked")
    other.close()
    check("back to the rollback journal", p.rows("PRAGMA journal_mode=DELETE"), [("delete",)])
    check("log gone", [os.path.exists(path + s) for s in ("-wal", "-shm")], [False, False])
    p.run("INSERT INTO t(x) VALUES('rollback mode again')")
    c = connect(path)
    check("sqlite sees rollback mode", one(c, "PRAGMA journal_mode"), [("delete",)])
    check("same rows", one(c, "SELECT count(*) FROM t"), [(rows[0][0] + 1,)])
    # SQLite switches while the probe has the file open in rollback mode
    check("sqlite switches to wal", one(c, "PRAGMA journal_mode=WAL"), [("wal",)])
    c.execute("INSERT INTO t(x) VALUES('written by sqlite into its log')")
    check("firn follows into wal", p.rows("PRAGMA journal_mode"), [("wal",)])
    check("firn reads sqlite's log", p.rows("SELECT count(*) FROM t"), [(rows[0][0] + 2,)])
    p.run("INSERT INTO t(x) VALUES('written by firn into the same log')")
    check("sqlite reads it", one(c, "SELECT count(*) FROM t"), [(rows[0][0] + 3,)])
    check("integrity after switching", one(c, "PRAGMA integrity_check"), [("ok",)])
    c.close()
    p.close()


def main():
    probe_bin = sys.argv[1]
    directory = tempfile.mkdtemp()
    path = os.path.join(directory, "w.db")
    try:
        for step in (both_directions, snapshots, checkpoints, big_transaction, switching):
            step(probe_bin, path)
    finally:
        shutil.rmtree(directory)
    print(f"  WAL beside SQLite: {len(FAILURES)} failures")
    return 1 if FAILURES else 0


if __name__ == "__main__":
    sys.exit(main())
