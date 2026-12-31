#!/usr/bin/env bash
# Structure starts: Firn against vanilla createStructures (villages, pillager outposts, stronghold rings).
# Compares chunk, structure, every jigsaw piece (position, rotation, box) and every junction.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
RANGE=${START_RANGE:-100}
SEEDS=${START_SEEDS:-"5 11 42 -7 123456789012"}

struct_probe start_probe
struct_data
struct_oracle WgVanilla WgStartOracle
# In the work dir: vanilla writes its logs into the current one.
(cd "$W" && "$JDK25/bin/java" -cp "$CP" WgStartOracle "$W/ref.txt" "$RANGE" 1 $SEEDS >"$W/jlog" 2>&1)
grep -q '^start' "$W/ref.txt" || { echo "  FAIL  oracle produced no starts"; tail -15 "$W/jlog"; exit 1; }
"$W/start_probe" "$W/data" "$RANGE" 1 $SEEDS >"$W/got.txt" || { echo "  FAIL  run start_probe"; head -3 "$W/got.txt"; exit 1; }
if ! cmp -s "$W/ref.txt" "$W/got.txt"; then
    echo "  FAIL  structure starts differ: $(diff "$W/ref.txt" "$W/got.txt" | grep -c '^<') vanilla lines of $(wc -l < "$W/ref.txt")"
    diff "$W/ref.txt" "$W/got.txt" | head -12
    [ -n "${KEEP:-}" ] && cp "$W/ref.txt" "$W/got.txt" "$KEEP/"
    exit 1
fi
echo "  ok    structure starts: $(grep -c '^start' "$W/ref.txt") starts, $(grep -c '^  [pc] ' "$W/ref.txt") pieces, $(grep -c '^    j' "$W/ref.txt") junctions, $(grep -c '^ring' "$W/ref.txt") ring positions identical (seeds $SEEDS, range $RANGE)"

# Negative control: a changed village salt must be noticed.
sed -i 's/10387312/10387311/' "$W/data/structure_set/villages.json"
"$W/start_probe" "$W/data" "$RANGE" 1 $SEEDS >"$W/bad.txt"
if cmp -s "$W/ref.txt" "$W/bad.txt"; then
    echo "  FAIL  negative control stayed green"
    exit 1
fi
echo "  ok    negative control goes red"
