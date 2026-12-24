#!/usr/bin/env bash
# Every diagnostic of both compilers has a stable code (docs/errors/README.md).
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB=$PWD/lib
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$FIRNC" bin/firnc1.fi -o "$work/firnc1"
python3 tools/diagcodes/check.py --corpus "$FIRNC" --corpus "$work/firnc1"
python3 tools/diagcodes/explain_check.py "$FIRNC" "$work/firnc1"
