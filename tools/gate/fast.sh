#!/usr/bin/env bash
# The check while working: only the test programs a change can break, at the default level.
# It replaces no merge gate (quick.sh): a compiler change is only tried on the language tests.
# Usage: fast.sh [changed file ...]   (default: everything that differs from origin/main)
# Env:   GATE_JOBS (programs at once, 16)
set -uo pipefail
cd "$(dirname "$0")/../.."
export FIRNC=$PWD/compiler/target/fast/firnc FIRNLIB=$PWD/lib
export GATE_JOBS=${GATE_JOBS:-16} TEST_LEVELS=devfast
started=$SECONDS
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

if [ "$#" -gt 0 ]; then
    changed=("$@")
else
    mapfile -t changed < <({ git diff --name-only "$(git merge-base origin/main HEAD)"
                             git ls-files --others --exclude-standard; } | sort -u)
fi
[ "${#changed[@]}" -gt 0 ] || { echo "nothing changed"; exit 0; }

if ! cargo build --profile fast --manifest-path compiler/Cargo.toml > "$W/build.log" 2>&1; then
    tail -30 "$W/build.log"
    echo "FAST FAIL: the compiler does not build"
    exit 1
fi
built=$((SECONDS - started))

ls tests/*.fi | python3 -B tools/testcases/bundle/affected.py "${changed[@]}" > "$W/tests" || exit 1
printf '%s\n' "${changed[@]}" | grep '^tests/neg/.*\.fi$' >> "$W/tests"
sed -i '/^$/d' "$W/tests"
bash tools/testcases/run_many.sh < "$W/tests"
rc=$?
echo "FAST $([ "$rc" -eq 0 ] && echo PASS || echo FAIL): $(wc -l < "$W/tests") test programs," \
     "compiler $built s, tests $((SECONDS - started - built)) s"
exit "$rc"
