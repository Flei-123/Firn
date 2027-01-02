#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""lib/db against SQLite in C, one statement at a time (linkbench.fi / linkbench_sqlite.c).

    linkbench.py <firn binary> <C binary> [--dir D] [--cases insert:wal:normal:1,...]
                 [--ir] [--runs 3] [--ops 4000]

Per case: CPU time per statement (median of the alternating runs) and, with --ir,
instructions per statement from callgrind (independent of the machine's load): the
difference between a long and a short run, so that setup costs cancel.
A case is op:journal:sync:batch.
"""
import argparse
import itertools
import os
import shutil
import statistics
import subprocess
import tempfile

DEFAULT_CASES = [
    ":".join(c) for c in itertools.product(
        ("insert", "redirect", "select"), ("delete", "wal"), ("off", "normal", "full"), ("1", "64"))
]
IR_SHORT, IR_LONG = 500, 2500


def command(binary, directory, case, count):
    db = os.path.join(directory, "link.db")
    for suffix in ("", "-journal", "-wal", "-shm"):
        if os.path.exists(db + suffix):
            os.remove(db + suffix)
    op, journal, sync, batch = case.split(":")
    return [binary, db, op, journal, sync, batch, str(count)]


def cpu_ns(binary, directory, case, count):
    out = subprocess.run(command(binary, directory, case, count), check=True,
                         capture_output=True, text=True).stdout.split()
    return int(out[1]) / count


def instructions(binary, directory, case, count):
    out_file = os.path.join(directory, "callgrind.out")
    subprocess.run(["valgrind", "--tool=callgrind", "--callgrind-out-file=" + out_file]
                   + command(binary, directory, case, count), check=True, capture_output=True)
    with open(out_file) as f:
        for line in f:
            if line.startswith("totals:"):
                return int(line.split()[1])
    raise RuntimeError("callgrind wrote no totals")


def ir_per_op(binary, directory, case):
    long_run = instructions(binary, directory, case, IR_LONG)
    return (long_run - instructions(binary, directory, case, IR_SHORT)) / (IR_LONG - IR_SHORT)


def measure(args, directory, case):
    times = ([], [])
    for _ in range(args.runs):
        for i, binary in enumerate((args.firn, args.c)):
            times[i].append(cpu_ns(binary, directory, case, args.ops))
    row = [statistics.median(t) / 1000 for t in times]
    if args.ir:
        row += [ir_per_op(b, directory, case) for b in (args.firn, args.c)]
    return row


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("firn")
    parser.add_argument("c")
    parser.add_argument("--dir", default=None)
    parser.add_argument("--cases", default=",".join(DEFAULT_CASES))
    parser.add_argument("--ir", action="store_true")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--ops", type=int, default=4000)
    args = parser.parse_args()
    directory = tempfile.mkdtemp(dir=args.dir)
    header = f"{'case':28} {'firn us':>9} {'C us':>9} {'C/firn':>7}"
    if args.ir:
        header += f" {'firn Ir':>9} {'C Ir':>9} {'C/firn':>7}"
    print(header, flush=True)
    try:
        for case in args.cases.split(","):
            row = measure(args, directory, case)
            line = f"{case:28} {row[0]:9.2f} {row[1]:9.2f} {row[1] / row[0]:7.2f}"
            if args.ir:
                line += f" {row[2]:9.0f} {row[3]:9.0f} {row[3] / row[2]:7.2f}"
            print(line, flush=True)
    finally:
        shutil.rmtree(directory)


if __name__ == "__main__":
    main()
