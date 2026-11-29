#!/usr/bin/env python3
"""tools/jsonbench/py_ref.py -- the Python yardstick for tools/jsonbench/bench.fi.

    py_ref.py <parse|write|writec> <file> <repetitions>

Prints the best repetition in microseconds (json.loads / json.dumps, C accelerated).
"""
import json
import sys
import time


def best_of(fn, reps):
    best = None
    for _ in range(reps):
        t0 = time.perf_counter()
        fn()
        dt = time.perf_counter() - t0
        if best is None or dt < best:
            best = dt
    return int(best * 1e6)


def main():
    mode, path, reps = sys.argv[1], sys.argv[2], int(sys.argv[3])
    with open(path, "rb") as fh:
        raw = fh.read()
    text = raw.decode("utf-8")
    if mode == "parse":
        print(best_of(lambda: json.loads(text), reps))
        return
    doc = json.loads(text)
    if mode == "write":
        print(best_of(lambda: json.dumps(doc), reps))
    else:
        print(best_of(lambda: json.dumps(doc, sort_keys=True, separators=(",", ":")), reps))


if __name__ == "__main__":
    main()
