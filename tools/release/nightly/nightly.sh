#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -uo pipefail
REPO=${FIRN_NIGHTLY_REPO:-/root/firn}
REF=${FIRN_NIGHTLY_REF:-origin/main}
OUT=${FIRN_NIGHTLY_OUT:-/root/firn-publish/channels}
STATE=${FIRN_NIGHTLY_STATE:-/root/jarvis/data/firn-nightly}
REPORTS=${FIRN_NIGHTLY_REPORTS:-/root/jarvis/data/projects_kb/firn/reports}
CLIENT_BIN=${FIRN_NIGHTLY_CLIENT_BIN:-/root/.firn/bin}
KEEP_VERSIONS=${FIRN_NIGHTLY_KEEP:-14}
KEEP_LOG_DAYS=30
STAMP=$(TZ=Europe/Vienna date +%Y%m%d)
WIN_PLATFORM=windows-x86_64
WIN_TARGET=x86_64-pc-windows-gnu

mkdir -p "$STATE/logs" "$REPORTS"
exec 9> "$STATE/lock"
flock -n 9 || { echo "another nightly run is active"; exit 0; }
W=$(mktemp -d)
WT=$W/wt
LOG=$STATE/logs/$STAMP.log
GATE_LOGS=$W/gates
export CARGO_TARGET_DIR=$STATE/target
exec > >(tee "$LOG") 2>&1

cleanup() {
    git -C "$REPO" worktree remove --force "$WT" 2>/dev/null
    git -C "$REPO" worktree prune
    rm -rf "$W"
    find "$STATE/logs" -type f -mtime +$KEEP_LOG_DAYS -delete
}
trap cleanup EXIT

say() { echo "[$(date -u +%H:%M:%S)] $*"; }

write_report() {
    local status=$1 headline=$2 tail_log=${3:-}
    {
        echo "# Firn nightly $STAMP: $status"
        echo "- Commit: ${COMMIT:-unknown}"
        echo "- Version: ${VERSION:-unknown}"
        echo "- Log: $LOG"
        echo
        echo "$headline"
        if [ -n "$tail_log" ] && [ -f "$tail_log" ]; then
            echo
            echo '```'
            tail -n 25 "$tail_log"
            echo '```'
        fi
    } > "$REPORTS/nightly-$STAMP.md"
}

fail() {
    say "FAILED: $1"
    write_report red "$1" "${2:-$LOG}"
    exit 1
}

prepare_worktree() {
    git -C "$REPO" fetch -q origin || fail "git fetch origin failed"
    COMMIT=$(git -C "$REPO" rev-parse "$REF") || fail "unknown ref $REF"
    VERSION=0.1.$(git -C "$REPO" rev-list --count "$COMMIT")
    git -C "$REPO" worktree add -q --detach "$WT" "$COMMIT" || fail "git worktree add failed"
    say "ref $REF = $COMMIT, version $VERSION"
}

nothing_new() {
    local manifest=$OUT/nightly/manifest.json
    [ -f "$manifest" ] || return 1
    python3 -I "$WT/tools/release/manifest.py" check-newer "$manifest" "$VERSION" > /dev/null 2>&1 && return 1
    say "channel already has $VERSION or newer, nothing to do"
}

build() {
    say "building firnc (linux, $WIN_TARGET)"
    (cd "$WT" && /root/jarvis/bin/heavy cargo build --release --manifest-path compiler/Cargo.toml \
        && /root/jarvis/bin/heavy cargo build --release --target $WIN_TARGET --manifest-path compiler/Cargo.toml) > "$W/build.log" 2>&1 \
        || fail "compiler build failed" "$W/build.log"
    FIRNC=$CARGO_TARGET_DIR/release/firnc
    WIN_FIRNC=$CARGO_TARGET_DIR/$WIN_TARGET/release/firnc.exe
}

run_gates() {
    say "running gates"
    if ! bash "$WT/tools/release/nightly/gates.sh" "$FIRNC" "$GATE_LOGS" "$WIN_FIRNC"; then
        local first
        first=$(head -n 1 "$GATE_LOGS/failed.txt")
        fail "gate failed: $(tr '\n' ' ' < "$GATE_LOGS/failed.txt")" "$GATE_LOGS/$first.log"
    fi
}

publish() {
    say "publishing $VERSION to nightly"
    (cd "$WT" && bash tools/release/publish.sh --out "$OUT" --channel nightly --firnc "$FIRNC" \
        --firnc-for $WIN_PLATFORM="$WIN_FIRNC" --extras-cache "$STATE/windows-extras") > "$W/publish.log" 2>&1 \
        || fail "publish failed" "$W/publish.log"
    python3 -I "$WT/tools/release/manifest.py" prune "$OUT/nightly" "$KEEP_VERSIONS"
}

update_server() {
    say "firn update on the server"
    PATH=$CLIENT_BIN:$PATH firn update > "$W/update.log" 2>&1 || fail "firn update failed after publish" "$W/update.log"
}

# The whole test suite takes hours: its own unit, a report only, publication never waits for it.
start_full_suite() {
    cp "$WT/tools/gate/full_report.sh" "$STATE/full_report.sh"
    systemd-run --no-block --collect --unit="firn-full-suite-$STAMP" --setenv=HOME=/root --nice=19 \
        bash "$STATE/full_report.sh" "$COMMIT" || say "full suite not started (report only)"
}

prepare_worktree
nothing_new && exit 0
build
run_gates
publish
update_server
write_report green "Published $VERSION (linux-x86_64, $WIN_PLATFORM); server updated." "$W/update.log"
start_full_suite
say "done"
