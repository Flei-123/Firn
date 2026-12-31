#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/themeandroid.sh [shot-dir] -- the saved theme of an Android app, on an x86_64 emulator:
# apply by keyboard, survive a restart, undo, and reject a broken theme file.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
. tools/android/dismiss_anr.sh
emu_available || { echo "THEME ANDROID: no emulator -- not testable"; exit 77; }
PKG=org.firn.themefollow
W=$(mktemp -d "${TMPDIR:-/tmp}/themeandroid.XXXXXX")
SHOTS=${1:-$W/shots}
mkdir -p "$SHOTS"
export FIRNLIB="$PWD/lib"
trap 'emu_stop >/dev/null 2>&1; rm -rf "$W"' EXIT

bash tools/android/build.sh tools/fui/themeapply_main.fi --name ThemeFollow --package $PKG --abi x86_64 \
    --pick --out "$W/app.apk" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; exit 1; }
emu_start || { echo "THEME ANDROID: the emulator did not boot"; exit 2; }
$ADB install -r "$W/app.apk" >/dev/null

FAILED=0
TOTAL=0
check() {
    TOTAL=$((TOTAL + 1))
    if [ "$2" = "$3" ]; then echo "$1 OK"; else echo "$1 FAIL ($2, want $3)"; FAILED=$((FAILED + 1)); fi
}
# the system's splash screen, shown until the app has painted
SPLASH=1a1b20
# the colour of a pixel right of every widget, in the middle of the window
ground() {
    $ADB exec-out screencap -p >"$SHOTS/$1.png"
    python3 -I -c 'import sys; from PIL import Image; print("%02x%02x%02x" % Image.open(sys.argv[1]).convert("RGB").getpixel((1000, 1800)))' "$SHOTS/$1.png"
}
app_focused() { $ADB shell dumpsys window | grep >/dev/null -c "mCurrentFocus=.* $PKG/"; }
painted() { app_focused && [ "$(ground starting)" != $SPLASH ]; }
# a loaded emulator can drop a start: ask again, and never type into whatever else is on the screen
launch() {
    $ADB shell am force-stop $PKG
    local try poll
    for try in 1 2 3; do
        $ADB shell am start -n $PKG/org.firn.FirnMain >/dev/null 2>&1
        for poll in $(seq 30); do
            sleep 2
            dismiss_anr || true
            if painted; then
                rm -f "$SHOTS/starting.png"
                sleep 3
                return 0
            fi
        done
    done
    echo "THEME ANDROID: the app never came to the front"
    exit 1
}
press() {
    for _ in $(seq "$1"); do $ADB shell input keyevent KEYCODE_TAB; done
    $ADB shell input keyevent KEYCODE_ENTER
    sleep 4
}

launch
PLAIN=$(ground 1-plain)
press 1
THEMED=$(ground 2-nord)
check "apply repaints the app:" "$([ "$THEMED" != "$PLAIN" ] && echo changed || echo same)" changed
launch
check "a restart keeps the theme:" "$(ground 3-nord-restart)" "$THEMED"
# Tab order: Nord, Classic, Undo
press 3
check "undo restores the look:" "$(ground 4-undone)" "$PLAIN"
FILES=/sdcard/Android/data/$PKG/files/fui
check "the choice is stored in the app's own folder:" "$($ADB shell cat $FILES/previous | tr -d '\r')" nord
# only root may write into an app's folder from outside (emulator images allow it)
$ADB root >/dev/null && $ADB wait-for-device
$ADB shell "mkdir -p $FILES/themes && printf 'format = 1\nname = Bad\ntext = #ffffff\n' > $FILES/themes/bad.theme && printf bad > $FILES/active"
launch
check "a broken theme starts with the built-in look:" "$(ground 5-broken)" "$PLAIN"
echo "THEME ANDROID: $((TOTAL - FAILED))/$TOTAL cases hold"
exit "$((FAILED > 0))"
