#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# fetch.sh <dir>: everything run.sh needs from outside, at pinned versions.
# Only downloads: nothing that arrives here is executed on the host.
set -euo pipefail
dir=$1
mkdir -p "$dir"

BENCH_COMMIT=a688b9cc5be2ef3e39be42788d921c0a85cf099d
BLOOD_VERSION=0.0.25
BLOOD_COMMIT=427981f4d5a53da52eaa1f70b75170bd23c2de46
RATTLE_COMMIT=3237c1496bb7566637d2bacf51c67d8c984d4e56
RATTLE_BUILD=build-3237c1496
RATTLE_CI_COMMIT=7a3714fc3564680b453fac2bd3f9ce6b59c32f90
OHA_VERSION=1.17.0

# checkout <url> <commit> <folder>
checkout() {
    [ -d "$dir/$3" ] && return 0
    git init -q "$dir/$3"
    git -C "$dir/$3" fetch -q --depth 1 "$1" "$2"
    git -C "$dir/$3" checkout -q FETCH_HEAD
}

checkout https://github.com/raniellimontagna/blood-bench "$BENCH_COMMIT" blood-bench
checkout https://github.com/anthropics/rattle "$RATTLE_COMMIT" rattle-src
checkout https://github.com/iiviie/rattle-vs-rust "$RATTLE_CI_COMMIT" rattle-ci
checkout https://github.com/anomalyco/blood "$BLOOD_COMMIT" blood-src
# Blood resolves its own packages from the release tag of the compiler.
git -C "$dir/blood-src" tag -f "v$BLOOD_VERSION" HEAD > /dev/null

# release <url base> <folder> <archive> <checksum file>
release() {
    [ -d "$dir/$2" ] && return 0
    local tmp="$dir/$2.tmp"
    mkdir -p "$tmp/unpacked"
    curl -fsSL -o "$tmp/$3" "$1/$3"
    curl -fsSL -o "$tmp/$4" "$1/$4"
    (cd "$tmp" && sha256sum -c --ignore-missing "$4" > /dev/null)
    tar xzf "$tmp/$3" -C "$tmp/unpacked"
    mv "$tmp/unpacked" "$dir/$2"
    rm -rf "$tmp"
}

release "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION" blood \
    "blood-$BLOOD_VERSION-linux-x86_64.tar.gz" SHA256SUMS.txt
release "https://github.com/Abreto/rattle-prebuilt/releases/download/$RATTLE_BUILD" rattle \
    "rattle-${RATTLE_COMMIT:0:9}-x86_64-linux.tar.gz" SHA256SUMS

if [ ! -d "$dir/vendor" ]; then
    # `cargo vendor` unpacks the crates without building any of them.
    cargo vendor --quiet --locked --manifest-path "$dir/blood-bench/api/rust/Cargo.toml" "$dir/vendor" > /dev/null
fi
if [ ! -x "$dir/oha/bin/oha" ]; then
    CARGO_TARGET_DIR="$dir/oha-target" cargo install --quiet oha --version "$OHA_VERSION" --locked --root "$dir/oha"
    rm -rf "$dir/oha-target"
fi
chmod -R a+rX "$dir"
