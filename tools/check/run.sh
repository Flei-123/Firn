#!/usr/bin/env bash
# Gate of `firnc check`: never a stale "all fine", and the messages of a build.
# Usage: bash tools/check/run.sh
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
STATUS=0
bash "$ROOT/tools/cache/run_edits.sh" || STATUS=1
bash "$ROOT/tools/check/neg_identity.sh" || STATUS=1
python3 "$ROOT/tools/check/random_edits.py" "$FIRNC" 300 || STATUS=1
exit $STATUS
