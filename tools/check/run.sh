#!/usr/bin/env bash
# Gate of `firnc check` and of the build after an edit, which share their state: never a
# stale "all fine", the messages of a build, and the program of a build from scratch.
# Usage: bash tools/check/run.sh
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
STATUS=0
bash "$ROOT/tools/cache/run_edits.sh" || STATUS=1
bash "$ROOT/tools/check/neg_identity.sh" || STATUS=1
python3 "$ROOT/tools/check/random_edits.py" "$FIRNC" 300 || STATUS=1
python3 "$ROOT/tools/cache/random_builds.py" "$FIRNC" 40 || STATUS=1
bash "$ROOT/tools/check/scale_gate.sh" || STATUS=1
exit $STATUS
