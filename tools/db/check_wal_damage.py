#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/db/check_wal_damage.py <sql_probe> [rounds] -- damaged -wal and -shm files.
#
# SQLite writes a database with several transactions still in its log; the log is then
# damaged (flipped octets, cut short, garbage appended, frames zeroed or swapped, header
# fields changed). Recovery must keep exactly the committed prefix before the damage:
# lib/db and SQLite, each on its own copy, have to read the same rows, and the file has to
# stay intact after lib/db has written to it. No crash, panic or hang.
import os
import random
import shutil
import sqlite3
import subprocess
import sys
import tempfile

RUNNER = os.environ.get("RUNNER", "").split()
WAL_HEADER, FRAME_HEADER, PAGE = 32, 24, 1024
FINGERPRINT = "SELECT count(*), sum(id), sum(a), sum(length(b)) FROM t"


def make_base(directory):
    """A database and its log as a crashed writer would leave them."""
    live = os.path.join(directory, "live.db")
    connection = sqlite3.connect(live, isolation_level=None)
    connection.execute(f"PRAGMA page_size={PAGE}")
    connection.execute("PRAGMA journal_mode=WAL")
    connection.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a INTEGER, b TEXT)")
    connection.execute("CREATE INDEX t_a ON t(a)")
    connection.execute("PRAGMA wal_checkpoint")
    connection.execute("PRAGMA wal_autocheckpoint=0")
    for txn in range(25):
        connection.execute("BEGIN")
        for i in range(random.randint(1, 12)):
            connection.execute("INSERT INTO t(a, b) VALUES (?, ?)", (txn, "x" * random.randint(1, 300)))
        connection.execute("UPDATE t SET a = a + 1 WHERE id % 11 = ?", (txn % 11,))
        connection.execute("COMMIT")
    base = os.path.join(directory, "base.db")
    shutil.copy(live, base)
    shutil.copy(live + "-wal", base + "-wal")
    connection.close()
    return base


def damage(wal):
    data = bytearray(open(wal, "rb").read())
    frame = FRAME_HEADER + PAGE
    frames = (len(data) - WAL_HEADER) // frame
    at = lambda n: WAL_HEADER + n * frame
    kind = random.choice(["flip", "flip", "cut", "append", "zero", "swap", "header", "commit"])
    if kind == "flip":
        for _ in range(random.randint(1, 4)):
            data[random.randrange(len(data))] ^= 1 << random.randrange(8)
    elif kind == "cut":
        del data[random.randrange(len(data)):]
    elif kind == "append":
        data += os.urandom(random.randint(1, 3 * frame))
    elif kind == "zero":
        n = random.randrange(frames)
        data[at(n):at(n + 1)] = bytes(frame)
    elif kind == "swap":
        n, m = random.sample(range(frames), 2)
        data[at(n):at(n + 1)], data[at(m):at(m + 1)] = data[at(m):at(m + 1)], data[at(n):at(n + 1)]
    elif kind == "header":
        offset = random.randrange(0, WAL_HEADER, 4)
        data[offset:offset + 4] = os.urandom(4)
    else:
        n = random.randrange(frames)
        data[at(n) + 4:at(n) + 8] = os.urandom(4)
    open(wal, "wb").write(data)
    return kind


def copy_base(base, target):
    shutil.copy(base, target)
    shutil.copy(base + "-wal", target + "-wal")
    if os.path.exists(target + "-shm"):
        os.remove(target + "-shm")


def sqlite_view(path):
    connection = sqlite3.connect(path)
    try:
        return "|".join("N" if v is None else f"I:{v}" for v in connection.execute(FINGERPRINT).fetchone())
    except sqlite3.Error as error:
        return f"error: {error}"
    finally:
        connection.close()


def probe_run(binary, path, statements):
    script = path + ".sql"
    with open(script, "w") as handle:
        handle.write("\n".join(statements) + "\n")
    return subprocess.run(RUNNER + [binary, path, script], capture_output=True, timeout=60, text=True)


def one_round(binary, base, directory):
    """None, or what went wrong."""
    mine, theirs = os.path.join(directory, "mine.db"), os.path.join(directory, "theirs.db")
    copy_base(base, mine)
    kind = damage(mine + "-wal")
    copy_base(mine, theirs)
    with open(mine + "-shm", "wb") as handle:
        handle.write(os.urandom(32768))  # a stale index: the first opener must not trust it
    try:
        run = probe_run(binary, mine, [FINGERPRINT, "INSERT INTO t(a, b) VALUES (99, 'after')",
                                       "PRAGMA integrity_check"])
    except subprocess.TimeoutExpired:
        return f"{kind}: TIMEOUT"
    lines = run.stdout.split("\n")
    if run.returncode != 0 or "panic" in run.stderr:
        return f"{kind}: exit {run.returncode} {run.stderr[:200]}"
    expected = sqlite_view(theirs)
    if expected.startswith("error:"):
        return None if any(line.startswith("E ") for line in lines) else f"{kind}: SQLite refuses, lib/db does not"
    if lines[0] != "R " + expected:
        return f"{kind}: lib/db reads {lines[0]!r}, SQLite reads {expected!r}"
    if lines[-3:-1] != ["R T:" + b"ok".hex(), "OK"]:
        return f"{kind}: not intact after writing: {lines[-4:]}"
    check = sqlite3.connect(mine)
    verdict = check.execute("PRAGMA integrity_check").fetchall()
    check.close()
    return None if verdict == [("ok",)] else f"{kind}: SQLite integrity_check {verdict[:2]}"


def main():
    binary = os.path.abspath(sys.argv[1])
    rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 200
    random.seed(11)
    scratch = "/dev/shm" if os.path.isdir("/dev/shm") else None
    bad = []
    with tempfile.TemporaryDirectory(dir=scratch) as directory:
        base = make_base(directory)
        for number in range(rounds):
            problem = one_round(binary, base, directory)
            if problem:
                bad.append(f"round {number} {problem}")
    for line in bad[:20]:
        print("BAD", line)
    print(f"{rounds} damaged logs: {len(bad)} differences from SQLite, crashes or hangs")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
