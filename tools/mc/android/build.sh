#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/android/build.sh [out.apk] [abi] -- mcplay as an Android app. abi: arm64 (default) | x86_64 | both.
# tools/mc/android/build.sh --component <dir> [abi] -- the same build without an APK, for a host app (FleiLauncher):
# jniLibs/<abi>/libmcplay.so and assets/, including firn-versions.json (what `mcplay --list-versions` prints).
# The APK carries no Mojang files; the signing key comes from tools/android/build.sh (KEYSTORE, outside the repo).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../../.." && pwd)
COMPONENT=""
if [ "${1:-}" = --component ]; then
    COMPONENT=${2:?--component needs a directory}
    shift 2
    set -- "" "$@"
fi
OUT=${1:-$ROOT/build/android/mcplay/mcplay.apk}
ABI=${2:-arm64}
TARGET=(--out "$OUT")
[ -z "$COMPONENT" ] || TARGET=(--component "$COMPONENT")

# Our own synthesised sound bank goes into the APK (assets/sounds, listed in files.txt for lib/@android/plat/bundled_assets.fi).
. "$ROOT/tools/testkit/firnc.sh"
ASSETS=$(mktemp -d)
trap 'rm -rf "$ASSETS"' EXIT
FIRNLIB="$ROOT/lib" "$FIRNC" -o "$ASSETS/gen" "$ROOT/tools/sounds/gen/main.fi"
"$ASSETS/gen" "$ROOT/tools/sounds/mc.json" "$ASSETS/pack/sounds"
(cd "$ASSETS/pack/sounds" && sha256sum -- * > "$ASSETS/files.txt")
mv "$ASSETS/files.txt" "$ASSETS/pack/sounds/"

bash "$ROOT/tools/android/build.sh" "$ROOT/demos/mcplay/main.fi" \
    --name mcplay --lib mcplay --package org.firn.mcplay --abi "$ABI" "${TARGET[@]}" \
    --permission android.permission.INTERNET --env-file "$HERE/env.txt" \
    --orientation sensorLandscape --fullscreen --assets "$ASSETS/pack"
if [ -n "$COMPONENT" ]; then
    python3 "$ROOT/tools/mcgen/gen_supported.py" --joinable > "$COMPONENT/assets/firn-versions.json"
fi
