#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/screenapp.sh -- A fUi SCREEN APP (examples/fui_apps/<app>) AS AN APK.
#
#   bash tools/android/screenapp.sh <app> [build.sh options]
#
# --pick is always on: a fUi app's file pickers and dialogs (lib/services) run on the activity it adds.
# Inter (lib/fui/fonts) and the app assets (examples/fui_apps/data) travel in the APK's assets/;
# plat.uifont and plat.assetio read them through the AssetManager. Default output:
# /root/jarvis-android-builds/fui-screen/<app>-<abi>.apk, ABI x86_64 (emulator); `--abi arm64` for a phone.
# Overrides (used by `fui build`): APP_MAIN, ASSETS_DIR, APP_ID, APP_TITLE, OUTDIR; FIRNC/NDK/SDK as in build.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
APP=${1:?app}; shift
ABI=x86_64
ARGS=()
while [ $# -gt 0 ]; do
    case "$1" in
        --abi) ABI=$2; shift 2 ;;
        *) ARGS+=("$1"); shift ;;
    esac
done
STAGE=$(mktemp -d "${TMPDIR:-/tmp}/screenapp.XXXXXX")
trap 'rm -rf "$STAGE"' EXIT
APP_MAIN=${APP_MAIN:-examples/fui_apps/$APP/main.fi}
ASSETS_DIR=${ASSETS_DIR:-examples/fui_apps/data}
APP_ID=${APP_ID:-com.fleitec.fui.$APP}
APP_TITLE=${APP_TITLE:-fUi $APP}
cp lib/fui/fonts/Inter-*.ttf "$STAGE/"
cp "$ASSETS_DIR"/* "$STAGE/" 2>/dev/null || true
OUTDIR=${OUTDIR:-/root/jarvis-android-builds/fui-screen}
mkdir -p "$OUTDIR"
bash tools/android/build.sh "$APP_MAIN" --name "$APP_TITLE" --package "$APP_ID" \
    --abi "$ABI" --assets "$STAGE" --pick --out "$OUTDIR/$APP-$ABI.apk" ${ARGS[@]+"${ARGS[@]}"}
