#!/usr/bin/env bash
# Structure starts: Firn against vanilla createStructures in all three dimensions.
# Compares chunk, structure, every piece (position, rotation, box), every junction and the stronghold rings.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
RANGE=${START_RANGE:-100}
SEEDS=${START_SEEDS:-"5 11 42 -7 123456789012"}
DIMS=${START_DIMS:-"overworld nether end"}
# Every (dimension, seed) pair is an independent job of one JVM and one probe.
JOBS=${START_JOBS:-5}

struct_probe start_probe
struct_data
struct_oracle WgVanilla WgStartOracle

# compare <dim> <seed>: both sides print the starts; leaves $D/ref.txt, $D/got.txt and $D/status.
compare() {
    local D="$W/$1_$2"
    mkdir -p "$D"
    # In the job's dir: vanilla writes its logs into the current one.
    (cd "$D" && oracle_java -cp "$CP" WgStartOracle "$D/ref.txt" "$1" "$RANGE" 1 "$2" >"$D/jlog" 2>&1)
    if ! grep -q '^start' "$D/ref.txt"; then echo "no-oracle" >"$D/status"; return; fi
    if ! "$W/start_probe" "$W/data" "$1" "$RANGE" 1 "$2" >"$D/got.txt"; then echo "probe-died" >"$D/status"; return; fi
    if cmp -s "$D/ref.txt" "$D/got.txt"; then echo ok >"$D/status"; else echo differ >"$D/status"; fi
}

# The changed salt of the negative control: <dim> <set> <salt> <new salt>.
CONTROLS=("overworld villages 10387312 10387311" "nether nether_complexes 30084232 30084231" "end end_cities 10387313 10387312")

# negative <dim> <set> <salt> <new salt>: its own data copy, so it can run beside the other jobs.
negative() {
    local D="$W/neg_$1" seed=${SEEDS%% *}
    mkdir -p "$D"
    cp -r "$W/data" "$D/data"
    sed -i "s/$3/$4/" "$D/data/structure_set/$2.json"
    "$W/start_probe" "$D/data" "$1" "$RANGE" 1 "$seed" >"$D/bad.txt" 2>&1
}

throttle() {
    while [ "$(jobs -rp | wc -l)" -ge "$JOBS" ]; do wait -n; done
}

for dim in $DIMS; do
    for seed in $SEEDS; do throttle; compare "$dim" "$seed" & done
done
for case in "${CONTROLS[@]}"; do
    read -r dim set salt other <<<"$case"
    case " $DIMS " in *" $dim "*) throttle; negative "$dim" "$set" "$salt" "$other" & ;; esac
done
wait

ERR=0
# count <dim> <pattern>: matching oracle lines over all seeds.
count() {
    cat "$W/$1"_*/ref.txt | grep -c "$2"
}

for dim in $DIMS; do
    for seed in $SEEDS; do
        D="$W/${dim}_$seed"
        status=$(cat "$D/status")
        [ "$status" = ok ] && continue
        ERR=1
        echo "  FAIL  $dim seed $seed structure starts: $status"
        [ "$status" = differ ] && diff "$D/ref.txt" "$D/got.txt" | head -12
        [ "$status" = no-oracle ] && tail -15 "$D/jlog"
        [ -n "${KEEP:-}" ] && cp "$D/ref.txt" "$KEEP/${dim}_$seed.ref" && cp "$D/got.txt" "$KEEP/${dim}_$seed.got"
    done
    [ $ERR = 0 ] && echo "  ok    $dim structure starts: $(count "$dim" '^start') starts, $(count "$dim" '^  [pc] ') pieces, $(count "$dim" '^    j') junctions, $(count "$dim" '^ring') ring positions identical (seeds $SEEDS, range $RANGE)"
    first="$W/${dim}_${SEEDS%% *}/ref.txt"
    if [ -s "$W/neg_$dim/bad.txt" ] && ! cmp -s "$first" "$W/neg_$dim/bad.txt"; then
        echo "  ok    $dim negative control goes red"
    else
        echo "  FAIL  $dim negative control stayed green"
        ERR=1
    fi
done
exit $ERR
