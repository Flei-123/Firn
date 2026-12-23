#!/usr/bin/env bash
# Module tests of firnc0; every failed test gets its own id.
set -uo pipefail
cd "$(dirname "$0")/../../.."
log=$(mktemp)
trap 'rm -f "$log"' EXIT
RUST_MIN_STACK=${RUST_MIN_STACK:-268435456} cargo test --release --manifest-path compiler/Cargo.toml --no-fail-fast -- --test-threads=4 > "$log" 2>&1
rc=$?
cat "$log"
sed -n 's/^test \(.*\) \.\.\. FAILED$/RED cargo_test:\1/p' "$log"
exit "$rc"
