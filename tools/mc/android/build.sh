#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/android/build.sh [out.apk] [abi] -- mcplay as an Android app. abi: arm64 (default) | x86_64 | both.
# The APK carries no Mojang files; the signing key comes from tools/android/build.sh (KEYSTORE, outside the repo).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../../.." && pwd)
OUT=${1:-$ROOT/build/android/mcplay/mcplay.apk}
ABI=${2:-arm64}
exec bash "$ROOT/tools/android/build.sh" "$ROOT/demos/mcplay/main.fi" \
    --name mcplay --package org.firn.mcplay --abi "$ABI" --out "$OUT" \
    --permission android.permission.INTERNET --env-file "$HERE/env.txt" \
    --orientation sensorLandscape --fullscreen
