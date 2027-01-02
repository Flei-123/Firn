#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# run.sh [result.json]: the link shortener of blood-bench in Firn, Blood,
# Rust axum and Rattle, built and measured on this machine.
#
#   /root/jarvis/bin/heavy bash bench/linkshort/compare/run.sh out.json
#
#   WORK=<dir>     keep downloads and builds there (default: a temp dir, removed)
#   BEFORE=<ref>   also measure Firn's server as of that commit
#   ROUNDS, SECONDS_PER_RUN, CORE_ONE, CORE_FOUR, LOAD_CORES: see measure.py
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
result=$(realpath -m "${1:-results.json}")
FIRNC=${FIRNC:-$root/compiler/target/release/firnc}
IMAGE=firn-linkshort-compare
if [ -n "${WORK:-}" ]; then
    mkdir -p "$WORK"
else
    WORK=$(mktemp -d)
    trap 'rm -rf "$WORK"' EXIT
fi
mkdir -p "$WORK/src" "$WORK/bin" "$WORK/out/work"
chmod 755 "$WORK" "$WORK/bin"
chmod -R a+rwX "$WORK/out"

bash "$here/fetch.sh" "$WORK/src"
docker build -q -t "$IMAGE" "$here" > /dev/null

# firn_build <source tree> <program.fi> <binary>
firn_build() {
    (cd "$1" && FIRNLIB="$1/lib" "$FIRNC" --opt-level=release-safe --unsafe=warn "$2" -o "$3" > "$3.log" 2>&1) \
        || { grep -A5 '^error' "$3.log"; exit 1; }
    rm -f "$3.log"
}
firn_build "$root" bench/linkshort/api.fi "$WORK/bin/api-firn"
firn_build "$root" bench/linkshort/compare/health_threads.fi "$WORK/bin/health-threads"
if [ -n "${BEFORE:-}" ]; then
    mkdir -p "$WORK/before"
    git -C "$root" archive "$BEFORE" lib bench | tar x -C "$WORK/before"
    firn_build "$WORK/before" bench/linkshort/api.fi "$WORK/bin/api-firn-before"
    rm -rf "$WORK/before"
fi

# Foreign compilers and programs: no network, nobody, nothing of the host
# but what is mounted. seccomp is off because Docker blocks io_uring, which
# Blood uses (blood-bench's README says the same).
contain() {
    docker run --rm --network none --user nobody --cap-drop ALL --security-opt no-new-privileges \
        --security-opt seccomp=unconfined --tmpfs /tmp:rw,exec,mode=1777 \
        -e CONTRACT_TIMEOUT -e DB_DIR -e ROUNDS -e SECONDS_PER_RUN -e CORE_ONE -e CORE_FOUR -e LOAD_CORES \
        -v "$WORK/src:/src:ro" -v "$WORK/bin:/bin-under-test:ro" -v "$WORK/out:/out" \
        -v "$here:/compare:ro" -v "$(rustc --print sysroot):/rust:ro" "$IMAGE" "$@"
}
contain bash /compare/build.sh
contain bash /compare/contract.sh firn blood rattle rust
contain python3 -B /compare/measure.py /out/work/results.json
cp "$WORK/out/work/results.json" "$result"
# files in out/ belong to nobody: remove them from inside a container
contain sh -c 'rm -rf /out/work /out/api-*'
echo "results: $result"
