#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/apptree.sh -- THE MEASUREMENT BEHIND docs/APP-TREE.md.
#
# Builds tools/fui/apptree_main.fi once and runs it three times (15 rounds
# each) with trees of up to 128 and up to 1024 nodes, then prints the median of
# every value per size (n128, n1024).
#
# Every run also paints each synthetic tree without culling (draw_nocull_us,
# the library culls since r101) and measures it again with the measure memo
# (measure_memo_us, r100). The pictures must stay the same octets (pix= is a
# checksum of the canvas); the script says WRONG otherwise.
#
# The binary lives in $W (default a temporary directory, removed afterwards).
# The numbers depend on the machine and its load -- docs/APP-TREE.md names the
# conditions of the run it quotes.
#
#     tools/fui/apptree.sh            both sizes
#     tools/fui/apptree.sh --quick    up to 128 nodes, one run
set -e
cd "$(dirname "$0")/../.."
ROOT="$(pwd)"
FIRNC="${FIRNC:-$ROOT/compiler/target/release/firnc}"
if [ -z "${W:-}" ]; then
    W="$(mktemp -d)"
    trap 'rm -rf "$W"' EXIT
fi
mkdir -p "$W"

FIRNLIB="$ROOT/lib" "$FIRNC" --opt-level=release-fast -o "$W/apptree" \
    tools/fui/apptree_main.fi
if [ "$1" = "--quick" ]; then
    "$W/apptree" 128 5
    exit $?
fi

# ---- three runs of each size, medians
# (culling is in the library since r101: every run paints with and without
# it, draw_us / draw_nocull_us, and fails when the octets differ)
cd "$W"
python3 - <<'EOF'
import re, statistics, subprocess, sys
sizes = [("n128", "128"), ("n1024", "1024")]
runs = {}
for rep in range(3):
    for name, mx in sizes:
        r = subprocess.run(["./apptree", mx, "15"], capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit("apptree.sh: %s exited %d\n%s" % (name, r.returncode, r.stdout))
        for line in r.stdout.splitlines():
            kv = dict(re.findall(r"(\w+)=([\d.]+)", line))
            if line.startswith("apptree bytes"):
                runs.setdefault((name, "bytes"), [line])
            elif line.startswith("apptree tree="):
                key = (name, line.split()[1][5:] + "/" + kv["nodes"])
                runs.setdefault(key, []).append(kv)
wrong = 0
pix = {}
for (name, tree), vals in sorted(runs.items()):
    if tree == "bytes":
        print(name, vals[0])
        continue
    sums = sorted(set(v["pix"] for v in vals))
    pix.setdefault(tree, set()).update(sums)
    med = {k: statistics.median(float(v[k]) for v in vals)
           for k in vals[0] if k != "pix"}
    print("%-7s %-13s" % (name, tree), " ".join(
        "%s=%g" % (k, med[k]) for k in med if k not in ("nodes",)),
        "pix=" + ",".join(sums))
for tree, sums in pix.items():
    if len(sums) != 1:
        print("apptree.sh: WRONG -- %s painted different octets: %s" % (tree, sorted(sums)))
        wrong += 1
sys.exit(1 if wrong else 0)
EOF
