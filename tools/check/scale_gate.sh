#!/usr/bin/env bash
# The work after one changed line must not grow with the program (scale_gate.py).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
exec python3 "$ROOT/tools/check/scale_gate.py" "${FIRNC:-$ROOT/compiler/target/release/firnc}"
