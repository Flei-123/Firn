#!/bin/sh
set -e
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
cd "$ROOT"
. "$ROOT/tools/testkit/firnc.sh"
FIRNLIB=$ROOT/lib "$FIRNC" --opt-level=${OPT:-dev} -o "$D/app" "$1" 2>&1 | head -${LINES_MAX:-40}
shift
FIRNLIB=$ROOT/lib "$D/app" "$@"
