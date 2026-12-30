#!/usr/bin/env bash
# tools/mc/run.sh -- every Minecraft library (lib/mc/mc_*.fi) with its tests.
#
#  1. tests/*_mc_*.fi in three build stages (tools/mc/testmc.sh)
#  2. tools/mc/<lib>/run.sh: the cross-check of each library against an
#     independent reference (python / node / java tools, never Mojang code).
#     Each prints a line `RESULT <name>: ok` and exits 0 on success.
#  3. the play runs against the real server, listed in tools/mc/play/play.list
#
# Usage: bash tools/mc/run.sh [name]     (name = a directory under tools/mc/ or a name of play.list)
# Env:   MC_PART=libs|play (one half), MC_SHARD=k/n (every n-th library or play line, from 0;
#        test.sh spreads the parts over several stages with it)
set -uo pipefail
cd "$(dirname "$0")/../.."
ERR=0
ONLY=${1:-}
PART=${MC_PART:-}
case "$PART" in ""|libs|play) ;; *) echo "MC_PART must be libs or play"; exit 2 ;; esac
SHARD_K=0
SHARD_N=1
if [ -n "${MC_SHARD:-}" ]; then
    SHARD_K=${MC_SHARD%/*}
    SHARD_N=${MC_SHARD#*/}
fi
export MC_VANILLA=${MC_VANILLA:-0}
export FIRNC=${FIRNC:-compiler/target/release/firnc}
[ -x "$FIRNC" ] || FIRNC=/root/firn/compiler/target/release/firnc
PLAY_LIST=tools/mc/play/play.list

play_names() { grep -v '^#' "$PLAY_LIST" | cut -d'|' -f1 | tr ',' '\n'; }

# r220: a firnc older than r167 makes every GL stage (mcplay MCPLAY_GL=1 with mesher threads) segfault in the first frame
if [ "$ONLY" = play ] || { [ -n "$ONLY" ] && play_names | grep -qxF "$ONLY"; } || [ -z "$ONLY" ]; then
    bash tools/mc/check_firnc.sh "$FIRNC" || { echo "RESULT mc: FAIL (stale firnc)"; exit 1; }
fi
# every .fi file of the tree must be in the canonical shape of firnfmt (test.sh section 23
# fails otherwise): format with `build/firnfmt -w <file>`; this builds it into a temp dir.
check_format() {
    local FT files bad
    FT=$(mktemp -d)
    if FIRNLIB="$(pwd)/lib" "$FIRNC" -o "$FT/firnfmt" tools/fmt/firnfmt.fi 2>"$FT/err"; then
        files=$(ls lib/mc/*.fi lib/mc/v*/*.fi tests/*_mc_*.fi demos/mcclient/*.fi demos/mcview/*.fi demos/mcplay/*.fi 2>/dev/null; find tools/mc -name '*.fi')
        if bad=$("$FT/firnfmt" -c $files 2>&1) ; then echo "  ok    all mc sources are in canonical shape (firnfmt -c)"
        else echo "  FAIL  not formatted (run firnfmt -w):"; echo "$bad" | head -10 | sed 's/^/        /'; ERR=$((ERR+1)); fi
    else echo "  FAIL  cannot build tools/fmt/firnfmt.fi"; head -5 "$FT/err"; ERR=$((ERR+1)); fi
    rm -rf "$FT"
}

# a fixed sleep after starting Xvfb fails on a loaded machine: wait with tools/mc/wait_display.sh
check_display_waits() {
    local bad
    bad=$(grep -rn -A1 --include='*.sh' '^ *Xvfb ' tools/mc | grep -E -- '-[0-9]+- *sleep ')
    if [ -z "$bad" ]; then echo "  ok    every Xvfb start waits for the display"
    else echo "  FAIL  fixed sleep after Xvfb (use tools/mc/wait_display.sh):"; echo "$bad" | head -10 | sed 's/^/        /'; ERR=$((ERR+1)); fi
}

run_libs() {
    local index=-1 script lib
    if [ -z "$ONLY" ] && [ "$SHARD_K" -eq 0 ]; then
        check_format
        node tools/mc/botlib/server_clock_test.cjs || { echo "  FAIL  botlib/server_clock_test"; ERR=$((ERR+1)); }
        node tools/mc/botlib/fence_test.cjs || { echo "  FAIL  botlib/fence_test"; ERR=$((ERR+1)); }
        node tools/mc/botlib/arrivals_test.cjs || { echo "  FAIL  botlib/arrivals_test"; ERR=$((ERR+1)); }
        check_display_waits
        bash tools/mc/testmc.sh || ERR=$((ERR+1))
    fi
    for script in tools/mc/*/run.sh; do
        [ -f "$script" ] || continue
        index=$((index + 1))
        [ $((index % SHARD_N)) -eq "$SHARD_K" ] || continue
        lib=$(basename "$(dirname "$script")")
        [ -n "$ONLY" ] && [ "$ONLY" != "$lib" ] && continue
        echo "== mc/$lib =="
        bash "$script" || ERR=$((ERR+1))
    done
}

# One line of play.list: "name[,alias]|flags|command". "on-request" lines run only when named.
run_play() {
    local index=-1 names flags command
    while IFS='|' read -r names flags command <&3; do
        case "$names" in ''|'#'*) continue ;; esac
        index=$((index + 1))
        [ $((index % SHARD_N)) -eq "$SHARD_K" ] || continue
        if [ -n "$ONLY" ]; then
            case ",$names," in *",$ONLY,"*) ;; *) continue ;; esac
        elif [ "$flags" = on-request ]; then
            continue
        fi
        echo "== mc/${names%%,*} =="
        bash -c "$command" || ERR=$((ERR+1))
    done 3< "$PLAY_LIST"
}

[ "$PART" = play ] || run_libs
[ "$PART" = libs ] || run_play
if [ $ERR -eq 0 ]; then echo "RESULT mc${PART:+ $PART}: ok"; else echo "RESULT mc${PART:+ $PART}: $ERR failing parts"; fi
exit $ERR
