#!/usr/bin/env bash
set -euo pipefail
bin="${1:?binary}"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
valgrind --tool=callgrind --callgrind-out-file="$dir/cg.out" "$bin" > /dev/null 2> "$dir/err.log"
callgrind_annotate "$dir/cg.out" 2> /dev/null | python3 -I -c '
import re, sys
rows = []
for line in sys.stdin:
    m = re.match(r"\s*([\d,]+)\s+\(\s*[\d.]+%\)\s+[^:\s]+:(0x[0-9a-f]+)(\x27\d+)?\s", line)
    if m:
        rows.append((int(m.group(1).replace(",", "")), m.group(2)))
top = rows[0][1]
print("%.2f M" % (sum(n for n, a in rows if a == top) / 1e6))
'
