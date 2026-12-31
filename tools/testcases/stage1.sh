#!/usr/bin/env bash
# tests/*.fi through firnc1; tools/diff_c0c1.sh only covers tests/diff.
# A program firnc1 itself declares out of reach (exit 3..6) is counted, not red.
# Level: dev-fast, the default, which also runs the run-time check proofs (`not_mode: opt`).
# firnc1 has no `--test` yet (testkit files count as unsupported, NO_TEST_MODE) and
# no tail-call elimination: STAGE1_LEVEL=opt is red on tests/4443_tailrec_deep.fi.
# Usage: bash tools/testcases/stage1.sh   (env: FIRNC = stage 0, GATE_JOBS, STAGE1_LEVEL)
set -uo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB=$PWD/lib
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

"${FIRNC:-compiler/target/release/firnc}" --opt-level=release-fast bin/firnc1.fi -o "$T/firnc1" || exit 1
# firnc1 declares single programs out of reach, a bundle would hide which one.
export BUNDLE=off NO_TEST_MODE=1 FIRNC=$T/firnc1 TEST_LEVELS=${STAGE1_LEVEL:-devfast} UNSUPPORTED_EXITS="3 4 5 6" UNSUPPORTED_LOG=$T/unsupported
: > "$UNSUPPORTED_LOG"
for f in tests/*.fi; do
    head -n 3 "$f" | grep >/dev/null -c '^// firnc1_skip' || echo "$f"
done > "$T/list"

bash tools/testcases/run_many.sh < "$T/list"
rc=$?
echo "STAGE1 PROGRAMS: $(wc -l < "$T/list")  UNSUPPORTED: $(sort -u "$UNSUPPORTED_LOG" | wc -l)"
exit "$rc"
