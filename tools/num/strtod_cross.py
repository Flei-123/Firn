#!/usr/bin/env python3
"""tools/num/strtod_cross.py -- std.num parse_f64 against Python float().

    strtod_cross.py gen <count> <seed> <out.txt>
    strtod_cross.py check <in.txt> <bits.txt>

Strings of 1..24 digits with random point and exponent, shortest reprs of random
doubles, and exact midpoints between neighbouring doubles (the round-to-even cases)
with their last digit moved by one.
"""
import random
import struct
import sys
from decimal import Decimal, getcontext

getcontext().prec = 400


def bits_of(x):
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def rand_digits(rnd):
    n = rnd.choice([1, 2, 3, 5, 8, 12, 15, 16, 17, 18, 19, 19, 20, 22, 24])
    d = "".join(rnd.choice("0123456789") for _ in range(n)).lstrip("0") or "0"
    point = rnd.randrange(0, len(d) + 1)
    s = d[:point] + ("." + d[point:] if point < len(d) else "")
    if s.startswith("."):
        s = "0" + s
    if s.endswith("."):
        s = s[:-1]
    if rnd.randrange(3):
        s += "e%+d" % rnd.randrange(-345, 312)
    return s


def midpoint(rnd):
    while True:
        b = rnd.getrandbits(63)
        x = struct.unpack("<d", struct.pack("<Q", b))[0]
        if x == x and x != float("inf") and b < 0x7FEF000000000000:
            break
    y = struct.unpack("<d", struct.pack("<Q", b + 1))[0]
    mid = (Decimal(x) + Decimal(y)) / 2
    s = format(mid, "e")
    m, _, e = s.partition("e")
    digits = m.replace(".", "")
    out = []
    for delta in (0, 1, -1):
        v = int(digits) + delta
        out.append("%se%d" % (str(v), int(e) - (len(digits) - 1)))
    return out


def gen(count, seed, path):
    rnd = random.Random(seed)
    lines = []
    while len(lines) < count:
        k = rnd.randrange(4)
        if k == 0:
            lines.append(rand_digits(rnd))
        elif k == 1:
            x = struct.unpack("<d", struct.pack("<Q", rnd.getrandbits(63)))[0]
            if x == x and x != float("inf"):
                lines.append(repr(x))
        elif k == 2:
            lines.append("%s" % repr(rnd.random() * 10 ** rnd.randrange(-30, 30)))
        else:
            lines.extend(midpoint(rnd))
    with open(path, "w") as fh:
        fh.write("\n".join(lines[:count]) + "\n")


def check(inp, got):
    bad = 0
    n = 0
    with open(inp) as a, open(got) as b:
        for s, g in zip(a, b):
            s = s.strip()
            g = g.strip()
            n += 1
            want = bits_of(float(s))
            if g != str(want):
                bad += 1
                if bad < 10:
                    print("MISMATCH", s, "want", want, "got", g)
    print("strtod_cross: %d strings, %d mismatches" % (n, bad))
    return 1 if bad else 0


if __name__ == "__main__":
    if sys.argv[1] == "gen":
        gen(int(sys.argv[2]), int(sys.argv[3]), sys.argv[4])
    else:
        sys.exit(check(sys.argv[2], sys.argv[3]))
