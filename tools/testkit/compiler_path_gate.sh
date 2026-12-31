#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Scripts find the compiler through tools/testkit/firnc.sh / firnc.py only. A hard-wired
# compiler of another checkout builds with old code and still reports green.
cd "$(dirname "$0")/../.." || exit 1
# WHY the bracket: keeps this line from matching itself
found=$(git grep -nE '/root/fir[n][^/ ]*(/compiler|\}/compiler)' -- tools bench test.sh)
[ -z "$found" ] && { echo "  OK    no script builds with a compiler of another checkout"; exit 0; }
printf '  FAIL  use tools/testkit/firnc.sh (or firnc.py) instead:\n%s\n' "$found"
exit 1
