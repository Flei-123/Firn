# SPDX-License-Identifier: MPL-2.0
"""compare.py <oracle.txt> <probe.txt> <cases.txt>: trailing points in order, cloak corners (position and texel) as a set."""
import sys
from collections import defaultdict

TOLERANCE = 0.002  # blocks and texels; vanilla's sine comes from a table


def load(path):
    rows = defaultdict(list)
    for line in open(path):
        parts = line.split()
        try:
            rows[parts[0]].append([float(p) for p in parts[1:]])
        except (IndexError, ValueError):
            continue
    return rows


def close(a, b):
    return len(a) == len(b) and all(abs(x - y) <= TOLERANCE for x, y in zip(a, b))


def differs(name, vanilla, mine):
    if name.startswith("m"):
        return len(vanilla) != len(mine) or not all(close(a, b) for a, b in zip(vanilla, mine))
    left = list(mine)
    for corner in vanilla:
        hit = next((i for i, other in enumerate(left) if close(corner, other)), None)
        if hit is None:
            return True
        left.pop(hit)
    return bool(left)


vanilla, mine = load(sys.argv[1]), load(sys.argv[2])
expected = [line.split()[1] for line in open(sys.argv[3]) if line.startswith(("move ", "draw "))]
wrong = [name for name in expected if name not in vanilla]
wrong += [name for name in vanilla if differs(name, vanilla[name], mine.get(name, []))]
values = sum(len(row) for rows in vanilla.values() for row in rows)
print(f"  {len(vanilla)} cases, {values} values, {len(wrong)} wrong {' '.join(wrong[:5])}")
if wrong:
    print("FAIL cape differs from vanilla")
    sys.exit(1)
