#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/editor_close_check.sh -- Back in the editor with unsaved changes asks first (x86_64 emulator).
#
#   bash tools/android/editor_close_check.sh [shot dir]     (CTX_BOOTED=1 uses a running emulator)
# Exit 0 = every case holds; 77 = no emulator.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
. tools/android/dismiss_anr.sh
. tools/android/state.sh

emu_available || { echo "EDITOR CLOSE ANDROID: no emulator -- not testable"; exit 77; }
PKG=org.firn.editorclose
KEY_BACK=4
KEY_ENTER=66
FAILED=0
W=$(mktemp -d)
trap 'emu_stop; rm -rf "$W"' EXIT
OUT=${1:-$W}
mkdir -p "$OUT"
export FIRNLIB="$PWD/lib" FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
bash tools/android/build.sh examples/fui_apps/editor/main.fi --name editorclose --package $PKG --abi x86_64 \
    --out "$W/editor.apk" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; echo "EDITOR CLOSE ANDROID: build failed"; exit 1; }
[ -n "${CTX_BOOTED:-}" ] || emu_start || { echo "EDITOR CLOSE ANDROID: the emulator did not boot"; exit 2; }
$ADB install -r "$W/editor.apk" >/dev/null

in_front() { $ADB shell dumpsys activity activities | grep -E 'ResumedActivity' | grep >/dev/null -- "$PKG"; }
check() {
    if until_state "$2"; then echo "$1: ok"; else echo "$1: FAIL"; FAILED=$((FAILED + 1)); fi
}

start_app $PKG android.app.NativeActivity "in_front"
sleep 5
$ADB shell input text dirty
sleep 2
keyboard_up() { $ADB shell dumpsys input_method | grep >/dev/null -c 'mInputShown=true'; }
# typing opens the on-screen keyboard, and the system gives the first Back to it
if keyboard_up; then
    $ADB shell input keyevent $KEY_BACK
    until_state "! keyboard_up" || true
    sleep 2
fi
$ADB shell input keyevent $KEY_BACK
sleep 3
$ADB exec-out screencap -p >"$OUT/asked.png"
check "back with unsaved changes keeps the editor" "in_front"
$ADB shell input keyevent $KEY_ENTER
sleep 3
check "yes closes the editor" "! in_front"
[ "$FAILED" = 0 ] && echo "EDITOR CLOSE ANDROID: PASSED" || echo "EDITOR CLOSE ANDROID: $FAILED FAILED"
exit $((FAILED > 0))
