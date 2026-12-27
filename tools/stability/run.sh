#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/../.."

. tools/testkit/parallel.sh

export FIRNLIB="$(pwd)/lib"
export TEST_JOBS=${GATE_JOBS:-12}
FIRNC=${FIRNC:-compiler/target/release/firnc}
MODES=${STABLE_MODES:-"dev-fast release-fast"}
STABLE=tests/stable
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

if [ ! -x "$FIRNC" ]; then
    echo "stability: compiler missing: $FIRNC"
    exit 1
fi

broken=0
checked=0
report() {
    echo "  BROKEN $1"
    [ -n "${2:-}" ] && printf '%s\n' "$2" | head -4 | sed 's/^/      /'
    broken=$((broken + 1))
}

echo "== frozen files =="
actual=$(cd "$STABLE" && find . -name '*.fi' | LC_ALL=C sort)
listed=$(awk '{print $2}' "$STABLE/MANIFEST.sha256" | LC_ALL=C sort)
if [ "$actual" != "$listed" ]; then
    report "file set of $STABLE differs from MANIFEST.sha256" "$(diff <(echo "$listed") <(echo "$actual") | head -4)"
fi
sumout=$(cd "$STABLE" && sha256sum -c --quiet MANIFEST.sha256 2>&1)
if [ -n "$sumout" ]; then
    report "frozen golden program changed (a golden may only change with a new edition)" "$sumout"
fi

# The corpus is frozen with unmarked raw pointer code (sha256), so the later
# default `--unsafe=error` is turned down for it.
FROZEN_FLAGS="--edition=2026 --unsafe=warn"

# The workers below run in processes of their own (tools/testkit/parallel.sh counts for them).
bad() { report "$1"; }
worker_report() {   # $1 = finding, $2 = excerpt
    echo "@bad $1"
    [ -z "${2:-}" ] || head -4 <<< "$2" | sed 's/^/      /'
}

golden_worker() {   # $1 = file, $2 = work folder: line 1 holds the output or the exit code
    local base header mode want got rc moves_flag=""
    base=$(basename "$1" .fi)
    header=$(head -1 "$1")
    grep -qx "$base" tools/stability/moves_off.txt && moves_flag="--moves=off"
    for mode in $MODES; do
        echo "+checked 1"
        if ! "$FIRNC" $FROZEN_FLAGS $moves_flag --opt-level="$mode" -o "$2/program" "$1" > "$2/errors" 2>&1; then
            worker_report "$base [$mode]: no longer compiles" "$(cat "$2/errors")"
            continue
        fi
        case "$header" in
            *expect_out:*)
                want=${header#*expect_out: }
                { got=$(timeout 20 "$2/program" 2> /dev/null); rc=$?; } 2> /dev/null
                if [ "$rc" -ne 0 ] || [ "$got" != "$want" ]; then
                    worker_report "$base [$mode]: output '$got' (exit $rc), wanted '$want'"
                fi
                ;;
            *expect_exit:*)
                want=${header#*expect_exit: }
                { timeout 20 "$2/program" > /dev/null 2>&1; rc=$?; } 2> /dev/null
                [ "$rc" = "$want" ] || worker_report "$base [$mode]: exit code $rc, wanted $want"
                ;;
        esac
    done
}

levels_worker() {   # $1 = file, $2 = work folder: line 1 holds one exit code per level
    local base spec pair mode flag rc
    base=$(basename "$1" .fi)
    spec=$(head -1 "$1")
    for pair in ${spec#*expect_levels: }; do
        mode=${pair%%=*}
        flag="--opt-level=$mode"
        [ "$mode" = dev ] && flag="--no-opt"
        echo "+checked 1"
        if ! "$FIRNC" $FROZEN_FLAGS $flag -o "$2/program" "$1" > "$2/errors" 2>&1; then
            worker_report "levels/$base [$mode]: no longer compiles" "$(cat "$2/errors")"
            continue
        fi
        { timeout 20 "$2/program" > /dev/null 2>&1; rc=$?; } 2> /dev/null
        [ "$rc" = "${pair#*=}" ] || worker_report "levels/$base [$mode]: exit code $rc, wanted ${pair#*=}"
    done
}

rejected_worker() {   # $1 = file, $2 = work folder
    local base rc
    base=$(basename "$1" .fi)
    echo "+checked 1"
    "$FIRNC" $FROZEN_FLAGS --opt-level=dev-fast -o "$2/program" "$1" > "$2/errors" 2>&1
    rc=$?
    if [ "$rc" -eq 0 ]; then
        worker_report "$base: is accepted now (the rule was loosened or removed)"
    elif [ "$rc" -ge 100 ] || grep -q panicked "$2/errors"; then
        worker_report "$base: compiler crashed instead of rejecting (exit $rc)" "$(head -3 "$2/errors")"
    fi
}

echo "== golden programs =="
par_tally < <(ls "$STABLE"/*.fi | par_each golden_worker "$PAR_SERIAL_TABLE")
echo "== level semantics =="
par_tally < <(ls "$STABLE"/levels/*.fi | par_each levels_worker)
echo "== rejected programs =="
par_tally < <(ls "$STABLE"/neg/*.fi | par_each rejected_worker)

echo "== std API =="
if ! bash tools/stability/api_check.sh; then
    broken=$((broken + 1))
fi

echo "stability: $checked language checks, $broken broken"
[ "$broken" -eq 0 ]
