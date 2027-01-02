#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""compare.py <oracle> <probe>: every tick's body and head angle, within TOLERANCE millidegrees."""
import sys

TOLERANCE = 30  # vanilla computes in f32, the client in f64


def angles(path):
    rows = {}
    with open(path) as f:
        for line in f:
            w = line.split()
            if len(w) == 4 and w[1].isdigit():
                rows[(w[0], int(w[1]))] = (int(w[2]), int(w[3]))
    return rows


def off(a, b):
    return abs((a - b + 180000) % 360000 - 180000)


def main():
    want, got = angles(sys.argv[1]), angles(sys.argv[2])
    wrong = [k for k, v in want.items() if k not in got or any(off(a, b) > TOLERANCE for a, b in zip(v, got[k]))]
    for key in wrong[:8]:
        print("differs", key, "vanilla", want[key], "client", got.get(key))
    print("ticks compared", len(want), "wrong", len(wrong))
    return 1 if wrong or not want or len(got) != len(want) else 0


sys.exit(main())
