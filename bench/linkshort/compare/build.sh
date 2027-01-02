#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# build.sh: runs INSIDE the container (no network, nobody) and builds the
# foreign servers the way blood-bench's README does.
#   /src   what fetch.sh brought (read only)
#   /rust  the Rust toolchain (read only)
#   /out   the binaries; /out/work is scratch
set -euo pipefail
export HOME=/out/work/home
mkdir -p "$HOME"
cp -r /src/blood-bench/api /out/work/api
cd /out/work/api

# --- Rust (axum, SQLite in C)
export CARGO_HOME="$HOME/cargo" PATH="/rust/bin:$PATH"
mkdir -p "$CARGO_HOME"
printf '[source.crates-io]\nreplace-with = "vendored"\n[source.vendored]\ndirectory = "/src/vendor"\n' > "$CARGO_HOME/config.toml"
(cd rust && RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --offline --locked 2>&1 | tail -1)
cp rust/target/release/api /out/api-rust

# --- Blood
# Its packages come from the local clone, so this needs no network. The clone
# has to belong to the user that builds: git refuses a foreign one.
rm -rf "$HOME/blood-src"
cp -r /src/blood-src "$HOME/blood-src"
export BLOOD_PKG_OFFICIAL_REPO="$HOME/blood-src" BLOOD_PKG_ALLOW_LOCAL=1
(cd blood && /src/blood/blood pkg fetch && /src/blood/blood build api.main -o /out/api-blood) \
    && cp /out/api-blood /out/api-blood4 || echo "blood: build failed"

# --- Rattle (prebuilt compiler, its standard library compiled first)
rattle_bin=$(find /src/rattle -type f -name rattle -perm -u+x | head -1)
sqlite=$(find rust/target -name libsqlite3.a | head -1)
if [ -n "$rattle_bin" ] && RATTLE_ROOT=/src/rattle-src bash /src/rattle-ci/ci/library.sh "$rattle_bin" /out/work/rattle-std > /out/work/rattle-std.log 2>&1; then
    bash rattle/build.sh "$rattle_bin" /out/work/rattle-std "$PWD/$sqlite" /out/api-rattle || echo "rattle: build failed"
else
    echo "rattle: standard library failed"; tail -5 /out/work/rattle-std.log || true
fi
