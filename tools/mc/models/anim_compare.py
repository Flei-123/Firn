# SPDX-License-Identifier: MPL-2.0
"""anim_compare.py <oracle.txt> <probe.txt> <data_names.fi>: every part the client poses must match vanilla."""
import re
import sys

TOLERANCE = 0.01  # model pixels and radians

names = {m.group(1).lower(): int(m.group(2)) for m in re.finditer(r"const N_(\w+): i32 = (\d+)", open(sys.argv[3]).read())}
span = int(re.search(r"const INDEX_SPAN: i32 = (\d+)", open(sys.argv[3]).read()).group(1))


def code(part):
    base = part.rstrip("0123456789")
    return names.get(base, 0) * span + int(part[len(base):] or 0)


vanilla = {}
for line in open(sys.argv[1]):
    f = line.split()
    if len(f) == 8:
        vanilla[(f[0], code(f[1]))] = [float(v) for v in f[2:]]

def dyes(path):
    return {f[1]: f[2] for f in (line.split() for line in open(path)) if f and f[0] == "dye"}


compared, wrong, cases = 0, [], set()
if len(dyes(sys.argv[1])) != 16 or dyes(sys.argv[1]) != dyes(sys.argv[2]):
    wrong.append("dye colours differ")
for line in open(sys.argv[2]):
    f = line.split()
    if f and f[0] == "dye":
        continue
    if line.startswith("FAIL") or len(f) != 8:
        sys.exit("FAIL probe: " + line.strip())
    key = (f[0], int(f[1]))
    if key not in vanilla:
        wrong.append("%s part %s unknown to vanilla" % key)
        continue
    got = [int(v) / 1000.0 for v in f[2:]]
    compared += 1
    cases.add(f[0])
    if any(abs(g - w) > TOLERANCE for g, w in zip(got, vanilla[key])):
        wrong.append("%s part %d: got %s want %s" % (f[0], key[1], got, [round(v, 3) for v in vanilla[key]]))

expected = {k[0] for k in vanilla}
if expected - cases:
    wrong.append("cases without parts: %s" % sorted(expected - cases))
print("\n".join(wrong[:12]))
print("compared=%d cases=%d wrong=%d" % (compared, len(cases), len(wrong)))
sys.exit(1 if wrong or not compared else 0)
