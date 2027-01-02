#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/db/prof.py <binary> <callgrind.out> [top] [short.out] -- callgrind's report with
# function names: the Firn compiler writes no function symbols that callgrind understands,
# so the addresses are looked up in `nm -n` of the binary. With `short.out` (a run with
# fewer statements) its costs are subtracted, so that the setup cancels out.
import bisect
import re
import subprocess
import sys


def symbols(binary):
    listing = subprocess.run(["nm", "-n", binary], capture_output=True, text=True).stdout
    found = []
    for line in listing.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[1] in "tT":
            found.append((int(parts[0], 16), parts[2]))
    return found


def costs(syms, addresses, out):
    """Self cost in instructions per function."""
    report = subprocess.run(["callgrind_annotate", "--threshold=100", out],
                            capture_output=True, text=True).stdout
    total = {}
    for line in report.splitlines():
        m = re.match(r"\s*([\d,]+)\s+\(\s*[\d.]+%\)\s+\S+:0x([0-9a-f]+)", line)
        if not m:
            continue
        i = bisect.bisect_right(addresses, int(m.group(2), 16)) - 1
        name = syms[i][1] if i >= 0 else "?"
        total[name] = total.get(name, 0) + int(m.group(1).replace(",", ""))
    return total


def main():
    binary, out = sys.argv[1], sys.argv[2]
    top = int(sys.argv[3]) if len(sys.argv) > 3 else 40
    syms = symbols(binary)
    addresses = [a for a, _ in syms]
    total = costs(syms, addresses, out)
    if len(sys.argv) > 4:
        for name, ir in costs(syms, addresses, sys.argv[4]).items():
            total[name] = total.get(name, 0) - ir
    everything = sum(total.values())
    print(f"{everything:>14,}  total")
    for name, ir in sorted(total.items(), key=lambda kv: -kv[1])[:top]:
        print(f"{ir:>14,}  {100 * ir / everything:5.1f}%  {name}")


if __name__ == "__main__":
    main()
