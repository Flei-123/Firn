#!/usr/bin/env bash
# The whole test suite of one commit, as a report. It blocks no publication; the
# report counts consecutive green runs so that it can become a gate after three.
# Usage: full_report.sh <commit>   (started by tools/release/nightly/nightly.sh)
set -uo pipefail
REPO=${FIRN_NIGHTLY_REPO:-/root/firn}
STATE=${FIRN_NIGHTLY_STATE:-/root/jarvis/data/firn-nightly}
REPORTS=${FIRN_NIGHTLY_REPORTS:-/root/jarvis/data/projects_kb/firn/reports}
commit=${1:?usage: full_report.sh <commit>}
stamp=$(TZ=Europe/Vienna date +%Y%m%d)
report=$REPORTS/full-suite-$stamp.md
export STAGE_LOG_DIR=$STATE/full-suite-logs/$stamp
unset CARGO_TARGET_DIR   # the stages use compiler/target of their own worktree
W=$(mktemp -d)
trap 'git -C "$REPO" worktree remove --force "$W/wt" 2>/dev/null; rm -rf "$W"' EXIT
mkdir -p "$REPORTS" "$STAGE_LOG_DIR"

exec 9> "$STATE/full-suite.lock"
flock -n 9 || { echo "another full suite run is active"; exit 0; }
git -C "$REPO" worktree add -q --detach "$W/wt" "$commit" || exit 1

# A busy day queues a stage for hours; giving up in the queue would read as red.
(cd "$W/wt" && HEAVY_TIMELIMIT=120 HEAVY_WAIT=43200 bash tools/teststages/run.sh --parallel) > "$STAGE_LOG_DIR/summary.log" 2>&1
rc=$?

streak_file=$STATE/full-suite-green-streak
streak=0
[ "$rc" -eq 0 ] && streak=$(($(cat "$streak_file" 2>/dev/null || echo 0) + 1))
echo "$streak" > "$streak_file"
{
    echo "# Firn full suite $stamp: $([ "$rc" -eq 0 ] && echo green || echo red)"
    echo "- Commit: $commit"
    echo "- Green in a row: $streak (a publication gate only after 3)"
    echo "- Logs: $STAGE_LOG_DIR"
    echo
    echo '```'
    grep '^stage ' "$STAGE_LOG_DIR/summary.log"
    grep -h '^  FAIL ' "$STAGE_LOG_DIR"/stage*.log | head -40
    echo '```'
} > "$report"
find "$STATE/full-suite-logs" -mindepth 1 -maxdepth 1 -mtime +14 -exec rm -rf {} +
exit "$rc"
