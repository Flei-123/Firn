#!/usr/bin/env bash
# Every negative and positive test program, many at a time. A failure is run once
# more on its own: a program that measures time or threads can lose under load.
set -uo pipefail
cd "$(dirname "$0")/../../.."
export WORK
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

ls tests/neg/*.fi tests/*.fi tests/opt/*.fi examples/*.fi |
    xargs -P "${GATE_JOBS:-12}" -I{} sh -c 'timeout 300 bash tools/testcases/run_one.sh "$1" > /dev/null || echo "$1"' _ {} > "$WORK/suspects"

# No time limit is a verdict here: the few heavy programs (photo stacks) need
# several minutes on a loaded machine, so the retry gets a much longer one.
status=0
while IFS= read -r file; do
    if timeout 900 bash tools/testcases/run_one.sh "$file"; then
        echo "  load-flaky (passed on its own): $file"
    else
        echo "RED programs:$file"
        status=1
    fi
done < "$WORK/suspects"
exit "$status"
