#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/repaintarea.sh [tree...] -- painted and presented area per frame on an x86_64 emulator
# (tools/fui/repaintarea_main.fi). [tree] = source trees to measure (lib/ and tools/fui/), default: this one.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
emu_available || { echo "REPAINTAREA ANDROID: no emulator -- not testable"; exit 77; }
export FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
PKG=org.firn.repaintarea
POLLS=60
W=$(mktemp -d "${TMPDIR:-/tmp}/repaintarea.XXXXXX")
trap 'emu_stop >/dev/null 2>&1; rm -rf "$W"' EXIT
[ $# -gt 0 ] || set -- "$PWD"

n=0
for tree in "$@"; do
    n=$((n + 1))
    FIRNLIB="$tree/lib" bash tools/android/build.sh "$tree/tools/fui/repaintarea_main.fi" --name Area$n \
        --package $PKG$n --abi x86_64 --out "$W/app$n.apk" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; exit 1; }
done
emu_start || { echo "REPAINTAREA ANDROID: the emulator did not boot"; exit 2; }
n=0
for tree in "$@"; do
    n=$((n + 1))
    $ADB install -r "$W/app$n.apk" >/dev/null
    $ADB logcat -c
    $ADB shell am start -n $PKG$n/android.app.NativeActivity >/dev/null
    for _ in $(seq $POLLS); do
        $ADB logcat -d -s AREA:I | grep 'AREA *: done' >/dev/null && break
        sleep 1
    done
    echo "== $tree"
    $ADB logcat -d -s AREA:I | grep -o 'window_px=.*\|done'
done
