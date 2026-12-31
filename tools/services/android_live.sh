#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/services/android_live.sh -- lib/services on a running Android (emulator): examples/fui_apps/svcdemo is built
# twice (two packages), then taps drive open, open many, save, copy, paste, message and confirm with every way out,
# the dialog through a rotation and a trip home, and a second question while one is open. What the app SHOWS is read
# by OCR, the system's screens through uiautomator.
#
#   /root/jarvis/bin/heavy bash tools/services/android_live.sh      own emulator, removed at the end
#   SERIAL=emulator-5590 bash tools/services/android_live.sh         a running one (tools/android/accept.sh)
#   OUT=<dir>          keeps screenshots and logs
#   APKS=<dir>         takes <dir>/a.apk and <dir>/b.apk instead of building
set -uo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB=$PWD/lib
# tesseract's thread pool spins on a loaded machine: one screenshot takes minutes instead of seconds
export OMP_THREAD_LIMIT=1

PKG_A=com.fleitec.fui.svcdemo
PKG_B=com.fleitec.fui.svcdemo2
# open, save, clipboard both ways, dialog, storage, async, dir list, dir mutate (the constant lives with the others)
CAPS_ANDROID=$(sed -n 's/^CAPS_ANDROID=\([0-9]*\).*/\1/p' tools/services/conformance.sh)
WORK=$(mktemp -d)
OUT=${OUT:-$WORK/out}
mkdir -p "$OUT"
STARTED_EMULATOR=""
fails=0

. tools/android/dismiss_anr.sh
if [ -n "${SERIAL:-}" ]; then
    ADB="${ADB:-/root/android-sdk/platform-tools/adb} -s $SERIAL"
else
    AVD=${AVD:-svcgate} EMU_PORT=${EMU_PORT:-5596} ADB_PORT=${ADB_PORT:-5097}
    . tools/android/emulator.sh
    STARTED_EMULATOR=1
fi

cleanup() {
    if [ -n "$STARTED_EMULATOR" ]; then emu_stop; fi
    rm -rf "$WORK"
}
trap cleanup EXIT

build_apk() { # <file> <package> <label>
    APP_ID=$2 APP_TITLE=$3 OUTDIR="$WORK/$2" bash tools/android/screenapp.sh svcdemo >"$OUT/build-$2.log" 2>&1 &&
        cp "$WORK/$2/svcdemo-x86_64.apk" "$1"
}

pass() { echo "PASS $1"; }
fail() {
    echo "FAIL $1"
    fails=$((fails + 1))
    $ADB exec-out screencap -p >"$OUT/fail-$fails.png"
}

# ---- the app's own screen (canvas: OCR) ----
shot() { $ADB exec-out screencap -p >"$OUT/$1.png"; }
screen_text() { shot "$1" && tesseract "$OUT/$1.png" - --psm 11 2>/dev/null | tr '\n' ' ' | tr -s ' '; }

# <name> <regex>...: every regex appears on the screen within a while
expect() {
    local name=$1 text="" i re missing
    shift
    for i in $(seq 20); do
        text=$(screen_text "$name")
        missing=""
        for re in "$@"; do
            echo "$text" | grep >/dev/null -cE -- "$re" || missing=$re
        done
        if [ -z "$missing" ]; then pass "$name"; return 0; fi
        dismiss_anr || sleep 1
    done
    fail "$name: no '$missing' on the screen: $text"
    return 1
}

# Only the dark label text survives: tesseract skips a label inside the blue focus ring the last tap left behind.
ink_only() { # <in.png> <out.png>
    python3 -I -c 'import sys; from PIL import Image
Image.open(sys.argv[1]).convert("L").point(lambda v: 0 if v < 60 else 255).save(sys.argv[2])' "$1" "$2"
}

tap_button() { # <a word of the button's label; the topmost match is tapped>
    local i at
    for i in $(seq 10); do
        shot tap && ink_only "$OUT/tap.png" "$WORK/ink.png"
        at=$(python3 -I tools/android/ocr_words.py "$WORK/ink.png" "^$1$")
        if [ -n "$at" ]; then $ADB shell input tap $at; return 0; fi
        dismiss_anr || sleep 1
    done
    fail "button '$1' not found"
    return 1
}

# ---- the system's screens (pickers and dialogs: uiautomator) ----
ui_center() { # <regex for text or content-desc>: "x y" of the first such node
    $ADB shell uiautomator dump /sdcard/svc_ui.xml >/dev/null 2>&1
    $ADB shell cat /sdcard/svc_ui.xml | tr '>' '\n' | grep -E "(text|content-desc)=\"($1)\"" | head -1 |
        grep -oP 'bounds="\K[^"]+' | tr '[],' '   ' | awk '{print int(($1+$3)/2), int(($2+$4)/2)}'
}

ui_wait() { # <regex>: sets AT
    local i
    for i in $(seq 15); do
        AT=$(ui_center "$1")
        [ -n "$AT" ] && return 0
        dismiss_anr || sleep 1
    done
    return 1
}

ui_tap() { # <regex> [long]
    if ! ui_wait "$1"; then fail "no '$1' on the system screen"; return 1; fi
    if [ "${2:-}" = long ]; then $ADB shell input swipe $AT $AT 900; else $ADB shell input tap $AT; fi
    sleep 1
}

front() { $ADB shell dumpsys window 2>/dev/null | grep -m1 mCurrentFocus; }
wait_front() { # <regex of the focused window>
    local i
    for i in $(seq 20); do
        front | grep >/dev/null -cE "$1" && return 0
        dismiss_anr || sleep 1
    done
    fail "window '$1' never came to the front: $(front)"
    return 1
}
picker_open() { wait_front 'documentsui' && sleep 2; }
back_to_app() { # BACK until the app has the focus again
    local i
    for i in 1 2 3 4; do
        front | grep >/dev/null -c "$PKG_A/org.firn.FirnMain\|$PKG_A/android.app.NativeActivity" && return 0
        $ADB shell input keyevent KEYCODE_BACK
        sleep 2
    done
}

# the picker may start anywhere: go to Downloads unless the file is already in sight
goto_downloads() {
    ui_wait 'andsvc-one.txt' && return 0
    ui_tap 'Show roots' && ui_tap 'Downloads' && ui_wait 'andsvc-one.txt'
}

# The same intent the home screen icon sends, for the first start and for coming back: a different one makes Android
# put a second activity on top of the dialog instead of bringing the task to the front as it was.
launch() { # <package>
    $ADB shell monkey -p "$1" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
}

start_app() { # <package>
    launch "$1"
    sleep 6
    dismiss_anr && sleep 3
}

# ---- steps ----
check_open() {
    tap_button Open && picker_open || return
    goto_downloads || { fail "open: Downloads not reachable"; back_to_app; return; }
    shot picker-open
    ui_tap 'andsvc-one.txt' && wait_front "$PKG_A"
    expect open-done 'File open: done' 'alpha from the device'

    tap_button Open && picker_open && back_to_app
    expect open-canceled 'File open: canceled'
}

check_open_many() {
    tap_button many && picker_open || return
    goto_downloads || { fail "open many: Downloads not reachable"; back_to_app; return; }
    ui_tap 'andsvc-one.txt' long && ui_tap 'andsvc-two.txt'
    shot picker-many
    ui_tap 'SELECT|Select|OPEN|Open' && wait_front "$PKG_A"
    expect open-many 'File open: done' 'alpha from the device' 'beta from the device'
}

check_save() {
    $ADB shell rm -f /sdcard/Download/svcdemo.txt
    tap_button Save && picker_open || return
    shot picker-save
    ui_tap 'SAVE|Save' && wait_front "$PKG_A"
    expect save-done 'File save: done' 'svcdemo.txt'
    local saved
    saved=$($ADB shell 'cat /sdcard/Download/svcdemo*.txt' | tr -d '\r')
    if [ "$saved" = "saved by svcdemo" ]; then pass save-content; else fail "save content: '$saved'"; fi

    tap_button Save && picker_open && back_to_app
    expect save-canceled 'File save: canceled'
}

check_clipboard() {
    tap_button Copy
    expect copied 'Clipboard: copied'
    sleep 6 # Android's "copied" preview covers the lower buttons for a moment
    # the second app never copied anything: what it pastes comes from the system clipboard
    $ADB shell am force-stop $PKG_A
    start_app $PKG_B
    tap_button Paste
    expect pasted-in-other-app 'Clipboard: pasted' 'copied by svcdemo'
    $ADB shell am force-stop $PKG_B
    start_app $PKG_A
}

check_dialogs() {
    tap_button Message
    ui_wait 'Hello from svcdemo' && shot dialog-message
    ui_tap 'OK' && expect message-ok 'Dialog: closed with OK'

    tap_button Message
    ui_wait 'Hello from svcdemo' && $ADB shell input keyevent KEYCODE_BACK
    expect message-canceled 'Dialog: canceled'

    tap_button Confirm
    ui_wait 'Proceed\?' && shot dialog-confirm
    ui_tap 'Yes|YES' && expect confirm-yes 'Confirm: yes'

    tap_button Confirm
    ui_tap 'No|NO' && expect confirm-no 'Confirm: no'

    tap_button Confirm
    ui_wait 'Proceed\?' && $ADB shell input keyevent KEYCODE_BACK
    expect confirm-canceled 'Confirm: canceled'
}

check_rotation() {
    tap_button Confirm
    ui_wait 'Proceed\?' || { fail "rotation: no dialog"; return; }
    set_rotation 1 || fail "rotation: the screen did not turn"
    if ui_wait 'Proceed\?'; then shot dialog-rotated; pass dialog-survives-rotation; else fail "rotation: dialog gone"; fi
    ui_tap 'Yes|YES'
    set_rotation 0
    unset WANT_ROTATION
    expect rotation-answer 'Confirm: yes'
}

check_background() {
    tap_button Confirm
    ui_wait 'Proceed\?' || { fail "background: no dialog"; return; }
    $ADB shell input keyevent KEYCODE_HOME
    sleep 5
    launch $PKG_A
    if ui_wait 'Proceed\?'; then shot dialog-after-home; pass dialog-survives-background; else fail "background: dialog gone"; fi
    ui_tap 'No|NO'
    expect background-answer 'Confirm: no'
}

check_busy() {
    tap_button Ask
    ui_wait 'Proceed\?' || { fail "busy: no dialog"; return; }
    ui_tap 'Yes|YES'
    expect second-question-busy 'Confirm: yes' 'busy'
}

# ---- run ----
if [ -n "${APKS:-}" ]; then
    cp "$APKS/a.apk" "$APKS/b.apk" "$WORK/"
else
    build_apk "$WORK/a.apk" $PKG_A "fUi svcdemo" && build_apk "$WORK/b.apk" $PKG_B "fUi svcdemo B" ||
        { echo "FAIL build"; tail -n 5 "$OUT"/build-*.log; exit 1; }
fi
[ -n "$STARTED_EMULATOR" ] && { emu_start || { echo "FAIL emulator did not boot"; exit 2; }; }
$ADB shell setprop debug.checkjni 1 # a wrong JNI call aborts the app instead of passing by luck
$ADB install -r "$WORK/a.apk" >/dev/null && $ADB install -r "$WORK/b.apk" >/dev/null || { echo "FAIL install"; exit 1; }
printf 'alpha from the device' >"$WORK/andsvc-one.txt"
printf 'beta from the device' >"$WORK/andsvc-two.txt"
$ADB push "$WORK/andsvc-one.txt" "$WORK/andsvc-two.txt" /sdcard/Download/ >/dev/null
$ADB logcat -c
start_app $PKG_A
expect caps "Services demo" "$CAPS_ANDROID"
PID=$($ADB shell pidof $PKG_A | tr -d '\r')

check_open
check_open_many
check_save
check_dialogs
check_rotation
check_background
check_busy
# rotation, home and every picker must leave the SAME program running
if [ -n "$PID" ] && [ "$($ADB shell pidof $PKG_A | tr -d '\r')" = "$PID" ]; then pass same-process; else fail "the app restarted"; fi
check_clipboard

$ADB logcat -d >"$OUT/logcat.txt"
if grep -qE "FATAL EXCEPTION|Fatal signal|JNI DETECTED ERROR" "$OUT/logcat.txt"; then fail "crash lines in logcat"; else pass no-crash; fi
$ADB uninstall $PKG_A >/dev/null 2>&1
$ADB uninstall $PKG_B >/dev/null 2>&1
$ADB shell rm -f /sdcard/Download/andsvc-one.txt /sdcard/Download/andsvc-two.txt /sdcard/Download/svcdemo.txt /sdcard/svc_ui.xml

echo "services android live: $fails failures"
[ "$fails" -eq 0 ]
