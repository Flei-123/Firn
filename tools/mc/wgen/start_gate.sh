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
# compare <dim> <range> <data_root> <out>: both sides print the starts of one dimension.
compare() {
    # In the work dir: vanilla writes its logs into the current one.
    (cd "$W" && "$JDK25/bin/java" -cp "$CP" WgStartOracle "$W/ref.txt" "$1" "$2" 1 $SEEDS >"$W/jlog" 2>&1)
    grep -q '^start' "$W/ref.txt" || { echo "  FAIL  oracle produced no $1 starts"; tail -15 "$W/jlog"; exit 1; }
    "$W/start_probe" "$W/data" "$1" "$2" 1 $SEEDS >"$4" || { echo "  FAIL  run start_probe $1"; head -3 "$4"; exit 1; }
    cmp -s "$W/ref.txt" "$4"
}

# The changed salt of the negative control: <dim> <set> <salt> <new salt>.
for case in "overworld villages 10387312 10387311" "nether nether_complexes 30084232 30084231" "end end_cities 10387313 10387312"; do
    read -r dim set salt other <<<"$case"
    if ! compare "$dim" "$RANGE" "$W/data" "$W/got.txt"; then
        echo "  FAIL  $dim structure starts differ: $(diff "$W/ref.txt" "$W/got.txt" | grep -c '^<') vanilla lines of $(wc -l < "$W/ref.txt")"
        diff "$W/ref.txt" "$W/got.txt" | head -12
        [ -n "${KEEP:-}" ] && cp "$W/ref.txt" "$W/got.txt" "$KEEP/"
        exit 1
    fi
    echo "  ok    $dim structure starts: $(grep -c '^start' "$W/ref.txt") starts, $(grep -c '^  [pc] ' "$W/ref.txt") pieces, $(grep -c '^    j' "$W/ref.txt") junctions, $(grep -c '^ring' "$W/ref.txt") ring positions identical (seeds $SEEDS, range $RANGE)"
    sed -i "s/$salt/$other/" "$W/data/structure_set/$set.json"
    "$W/start_probe" "$W/data" "$dim" "$RANGE" 1 $SEEDS >"$W/bad.txt"
    if cmp -s "$W/ref.txt" "$W/bad.txt"; then
        echo "  FAIL  $dim negative control stayed green"
        exit 1
    fi
    echo "  ok    $dim negative control goes red"
    sed -i "s/$other/$salt/" "$W/data/structure_set/$set.json"
done
