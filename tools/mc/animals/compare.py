# SPDX-License-Identifier: MPL-2.0
"""compare.py <oracle.txt> <probe.txt> <data_names.fi>: parts and posture of every case must match vanilla."""
import re
import sys

TOLERANCE = 0.01  # model pixels, radians, blocks

source = open(sys.argv[3]).read()
names = {m.group(1).lower(): int(m.group(2)) for m in re.finditer(r"const N_(\w+): i32 = (\d+)", source)}
span = int(re.search(r"const INDEX_SPAN: i32 = (\d+)", source).group(1))


def code(part):
    if part == "posture":
        return part
    base = part.rstrip("0123456789")
    return str(names.get(base, 0) * span + int(part[len(base):] or 0))


vanilla = {}
for line in open(sys.argv[1]):
    f = line.split()
    if len(f) in (9, 14) and f[1] != "root":
        vanilla[(f[0], code(f[1]))] = [float(v) for v in f[2:]]

compared, wrong, cases = 0, [], set()
for line in open(sys.argv[2]):
    f = line.split()
    if line.startswith("FAIL") or len(f) not in (9, 14):
        sys.exit("FAIL probe: " + line.strip())
    key = (f[0], f[1])
    if key not in vanilla:
        wrong.append("%s part %s unknown to vanilla" % key)
        continue
    got = [int(v) / 1000.0 for v in f[2:]]
    if len(f) == 9:
        got[6] = int(f[8])
    compared += 1
    cases.add(f[0])
    if any(abs(g - w) > TOLERANCE for g, w in zip(got, vanilla[key])):
        wrong.append("%s part %s: got %s want %s" % (f[0], f[1], got, [round(v, 3) for v in vanilla[key]]))

missing = {k[0] for k in vanilla} - cases
if missing:
    wrong.append("cases without parts: %s" % sorted(missing))
print("\n".join(wrong[:25]))
print("compared=%d cases=%d wrong=%d" % (compared, len(cases), len(wrong)))
sys.exit(1 if wrong or not compared else 0)
