# shellcheck shell=bash
# tools/testkit/firnc.sh -- the one way a script finds the compiler (source it):
# FIRNC if the caller set it, else the compiler built in THIS checkout.
# WHY no other fallback: a compiler of another checkout is silently out of date.
if [ -z "${FIRNC:-}" ]; then
    FIRNC=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/compiler/target/release/firnc
fi
if [ ! -x "$FIRNC" ]; then
    echo "no compiler at $FIRNC -- run: cargo build --release --manifest-path compiler/Cargo.toml" >&2
    exit 1
fi
export FIRNC
