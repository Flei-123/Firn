#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/sysprefs_check.sh -- r319 on an emulator: tools/fui/sysprefs_live/main.fi as an app, the system's
# settings changed while it runs. Settings that only Java knows are read again when the app comes back to the front
# (as after a visit to the system settings).
set -uo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
. tools/android/dismiss_anr.sh
. tools/android/state.sh
emu_available || { echo "SYSPREFS ANDROID: no emulator -- not testable"; exit 77; }
export FIRNLIB="$PWD/lib"
PKG=org.firn.sysprefs
W=$(mktemp -d "${TMPDIR:-/tmp}/sysprefs-android.XXXXXX")
trap 'emu_stop >/dev/null 2>&1; rm -rf "$W"' EXIT
FAILED=0

bash tools/android/build.sh tools/fui/sysprefs_live/main.fi --name Sysprefs --package $PKG --abi x86_64 \
    --out "$W/app.apk" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; exit 1; }
emu_start || { echo "SYSPREFS ANDROID: the emulator did not boot"; exit 2; }
$ADB install -r "$W/app.apk" >/dev/null || exit 1
SDK_LEVEL=$($ADB shell getprop ro.build.version.sdk | tr -d '\r')
echo "   API $SDK_LEVEL"

last_line() { $ADB shell cat /sdcard/Android/data/$PKG/files/stdout.txt 2>/dev/null | tr -d '\r' | grep SYSPREFS | tail -1; }
expect() { # label pattern
    if until_state "last_line | grep >/dev/null -cE '$2'"; then
        echo "  ok    $1: $(last_line)"
    else
        echo "  FAIL  $1: want /$2/, last: $(last_line)"
        FAILED=1
    fi
}
start_app() { $ADB shell am start -n $PKG/android.app.NativeActivity >/dev/null 2>&1; }
# away and back, as a user does to reach the system settings
come_back() { $ADB shell input keyevent KEYCODE_HOME; until_state "! app_focused $PKG"; start_app; until_state "app_shown $PKG"; }

$ADB shell settings put system font_scale 1.0
$ADB shell settings put global animator_duration_scale 1.0
$ADB shell cmd uimode night no >/dev/null
start_app
expect "at start" 'motion=160 still=0 text=1000'
if [ -z "$(last_line)" ]; then
    # nothing at all: show why instead of failing every case after it
    $ADB shell cat /sdcard/Android/data/$PKG/files/stdout.txt 2>&1 | head -5
    $ADB logcat -d 2>/dev/null | grep -iE "$PKG|F DEBUG|AndroidRuntime|firn" | tail -30
    echo "SYSPREFS ANDROID: FAILED (no output)"
    exit 1
fi
$ADB shell settings put system font_scale 1.3
expect "text size live" 'text=1300'
$ADB shell cmd uimode night yes >/dev/null
BEFORE=$(last_line | sed 's/.* base=\([0-9a-f]*\).*/\1/')
expect "dark mode live" 'base=(0|[0-9a-f]{1,5}|[0-3][0-9a-f]{5}) '
echo "        ground now $BEFORE"
$ADB shell settings put global animator_duration_scale 0
come_back
expect "animations off" 'motion=0 still=1'
$ADB shell settings put global animator_duration_scale 1.0
come_back
expect "animations on again" 'motion=160 still=0'
$ADB shell settings put secure high_text_contrast_enabled 1
come_back
expect "high contrast text" 'base=0 .* flat=1'
$ADB shell settings put secure high_text_contrast_enabled 0
come_back
expect "high contrast off again" 'flat=0'
if [ "$SDK_LEVEL" -ge 31 ]; then
    ACCENT=$(last_line | sed 's/.*accent=\([0-9a-f]*\).*/\1/')
    $ADB shell "settings put secure theme_customization_overlay_packages '{\"android.theme.customization.accent_color\":\"FF0000\",\"android.theme.customization.system_palette\":\"FF0000\",\"android.theme.customization.theme_style\":\"VIBRANT\"}'"
    if until_state "[ \"\$(last_line | sed 's/.*accent=\([0-9a-f]*\).*/\1/')\" != \"$ACCENT\" ]"; then
        echo "  ok    accent colour live: $ACCENT -> $(last_line)"
    else
        come_back
        echo "  note  accent at start $ACCENT, after the palette change: $(last_line)"
    fi
fi
[ $FAILED = 0 ] && echo "SYSPREFS ANDROID: OK" || echo "SYSPREFS ANDROID: FAILED"
exit $FAILED
