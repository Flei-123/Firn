#!/usr/bin/env bash
# Runs the test programs named on stdin, many at a time, and prints the red ones.
# Most of them share a program (bundle/README.md); what no bundle proves green runs on its own.
# Env: FIRNC, FIRNLIB, GATE_JOBS (programs at once, 12), TEST_LEVELS, BUNDLE=off (never share).
# A failure is run once more on its own: a program that measures time or threads can lose under load.
set -uo pipefail
cd "$(dirname "$0")/../.."
export WORK
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

. tools/testkit/parallel.sh
suspect_worker() {   # prints the file if it is red
    timeout 300 bash tools/testcases/run_one.sh "$1" > /dev/null || echo "$1"
}
cat > "$WORK/files"
if [ "${BUNDLE:-on}" != off ] && [ -z "${TESTSKIP_ALL:-}" ]; then
    bash tools/testcases/bundle/run.sh < "$WORK/files" > "$WORK/alone" && mv "$WORK/alone" "$WORK/files"
fi
TEST_JOBS=${GATE_JOBS:-12} par_each suspect_worker "$PAR_SERIAL_TABLE" < "$WORK/files" | sed 's/^@crash //' > "$WORK/suspects"

# No time limit is a verdict here: the few heavy programs (photo stacks) need
# several minutes on a loaded machine, so the retry gets a much longer one.
status=0
while IFS= read -r file; do
    if timeout 1800 bash tools/testcases/run_one.sh "$file"; then
        echo "  load-flaky (passed on its own): $file"
    else
        echo "RED programs:$file"
        status=1
    fi
done < "$WORK/suspects"
exit "$status"
