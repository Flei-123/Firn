#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/ctxmenu_check.sh [shot-dir] -- the context menu on an x86_64 emulator with real input:
# long press, swipe, key and mouse requests, the edit menu of a text field, the soft keyboard.
#
#   bash tools/android/ctxmenu_check.sh            (starts its own emulator)
#   CTX_BOOTED=1 bash tools/android/ctxmenu_check.sh   (uses the one that runs)
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
. tools/android/dismiss_anr.sh
emu_available || { echo "CTXMENU ANDROID: no emulator -- not testable"; exit 77; }
PKG=org.firn.ctxmenutest
W=$(mktemp -d "${TMPDIR:-/tmp}/ctxandroid.XXXXXX")
SHOTS=${1:-$W/shots}
mkdir -p "$SHOTS"
export FIRNLIB="$PWD/lib" FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
if [ -z "${CTX_BOOTED:-}" ]; then trap 'emu_stop >/dev/null 2>&1; rm -rf "$W"' EXIT; else trap 'rm -rf "$W"' EXIT; fi

bash tools/android/build.sh tools/android/ctxmenu_app.fi --name CtxMenu --package $PKG --abi x86_64 \
    --out "$W/app.apk" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; exit 1; }
[ -n "${CTX_BOOTED:-}" ] || emu_start || { echo "CTXMENU ANDROID: the emulator did not boot"; exit 2; }
$ADB install -r "$W/app.apk" >/dev/null

FAILED=0
TOTAL=0
line() { $ADB logcat -d -s firn:I 2>/dev/null | grep ' ctx open=' | tail -1; }
field() { line | grep -o " $1=[0-9]*" | cut -d= -f2; }
text_now() { line | sed -n 's/.* text=\[\(.*\)\] say=.*/\1/p'; }
said() { line | sed -n 's/.* say=\[\(.*\)\].*/\1/p'; }
# waits until the newest state line satisfies the condition; generous, a loaded emulator delivers input late
until_state() {
    local deadline=$((SECONDS + 30))
    while [ "$SECONDS" -lt "$deadline" ]; do
        eval "$1" && return 0
        sleep 0.2
    done
    return 1
}
check() {
    TOTAL=$((TOTAL + 1))
    if until_state "$2"; then echo "$1: OK"; else echo "$1: FAIL ($(line | grep -o 'ctx .*'))"; FAILED=$((FAILED + 1)); fi
}
shot() { $ADB exec-out screencap -p >"$SHOTS/$1.png"; }
# a system dialog of the overloaded emulator covers the app and swallows input: clear it before every gesture
key() { dismiss_anr || true; $ADB shell input keyevent "$@"; }
tap() { dismiss_anr || true; $ADB shell input tap "$1" "$2"; }
hold() { dismiss_anr || true; $ADB shell input swipe "$1" "$2" "$1" "$2" 900; }
# A right click of a real mouse (a virtual device through uinput). Its cursor starts in the middle of the screen.
right_click() {
    {
        echo '{"id":1,"command":"register","name":"fui test mouse","vid":6353,"pid":20199,"bus":"usb","configuration":[
          {"type":"UI_SET_EVBIT","data":["EV_KEY","EV_REL"]},{"type":"UI_SET_KEYBIT","data":["BTN_LEFT","BTN_RIGHT"]},
          {"type":"UI_SET_RELBIT","data":["REL_X","REL_Y"]}]}'
        echo '{"id":1,"command":"delay","duration":1500}'
        echo '{"id":1,"command":"inject","events":["EV_REL","REL_X",1,"EV_SYN","SYN_REPORT",0]}'
        echo '{"id":1,"command":"delay","duration":200}'
        echo '{"id":1,"command":"inject","events":["EV_KEY","BTN_RIGHT",1,"EV_SYN","SYN_REPORT",0]}'
        echo '{"id":1,"command":"delay","duration":100}'
        echo '{"id":1,"command":"inject","events":["EV_KEY","BTN_RIGHT",0,"EV_SYN","SYN_REPORT",0]}'
        echo '{"id":1,"command":"delay","duration":1500}'
    } | $ADB shell uinput -
}

ROW_X=540
ROW_Y=1300
FIELD_X=200
FIELD_Y=163
KEYBOARD_MIN=400
LOW_ROW_Y=1470

$ADB logcat -c
$ADB shell am start -n $PKG/android.app.NativeActivity >/dev/null
until_state '[ -n "$(line)" ]' || { echo "CTXMENU ANDROID: the app did not start"; exit 1; }
dismiss_anr || true
for _ in $(seq 10); do
    tap $ROW_X $ROW_Y
    until_state '[ "$(field clicks)" -ge 1 ]' && break
done
FULL_BOTTOM=$(field bottom)
check "a tap is a click" '[ "$(field clicks)" -ge 1 ]'
C=$(field clicks)

hold $ROW_X $ROW_Y
check "a long press opens the menu" '[ "$(field open)" = 1 ]'
check "lifting the finger neither clicks nor picks an entry" '[ "$(field clicks)" = "$C" ] && [ "$(field runs)" = 0 ]'
shot 1-long-press
key KEYCODE_BACK
check "Back closes the menu and keeps the app" '[ "$(field open)" = 0 ] && [ -n "$($ADB shell pidof $PKG)" ]'

hold $ROW_X $ROW_Y
until_state '[ "$(field open)" = 1 ]' || true
key KEYCODE_DPAD_DOWN KEYCODE_ENTER
check "the entry runs" '[ "$(field runs)" = 1 ] && [ "$(field open)" = 0 ]'

$ADB shell input swipe $ROW_X 1700 $ROW_X 900 500
check "a swipe scrolls" '[ "$(field scroll)" -gt 0 ]'
check "a swipe opens no menu and clicks nothing" '[ "$(field open)" = 0 ] && [ "$(field clicks)" = "$C" ]'
S=$(field scroll)
# back up: the first swipe went to the end of the list
$ADB shell input swipe $ROW_X 1100 $ROW_X 1500 1800
check "a slow drag, longer than a long press, only scrolls" '[ "$(field scroll)" -lt "$S" ] && [ "$(field open)" = 0 ]'
$ADB shell input swipe $ROW_X 700 $ROW_X 1900 100
$ADB shell input swipe $ROW_X 700 $ROW_X 1900 100

right_click
check "the right mouse button opens the menu" '[ "$(field open)" = 1 ]'
check "the right button does not click" '[ "$(field clicks)" = "$C" ]'
shot 2-right-button
key KEYCODE_ESCAPE
check "Escape closes it" '[ "$(field open)" = 0 ]'

key KEYCODE_TAB
key KEYCODE_MENU
check "the menu key opens the menu of the focused element" '[ "$(field open)" = 1 ]'
key KEYCODE_ESCAPE
$ADB shell input keycombination KEYCODE_SHIFT_LEFT KEYCODE_F10
check "Shift+F10 opens it too" '[ "$(field open)" = 1 ]'
key KEYCODE_ESCAPE

keyboard_shown() { $ADB shell dumpsys input_method | grep >/dev/null -c mInputShown=true; }
# input sent while the keyboard is still starting gets lost, and the case above it would test no keyboard at all
open_keyboard() {
    tap $FIELD_X $FIELD_Y
    check "the soft keyboard comes up" keyboard_shown
    sleep 2
}
open_keyboard
$ADB shell input text hello
check "typing reaches the field" '[ "$(text_now)" = hello ]'
# picks the entry whose announcement starts with $1
choose() {
    for _ in $(seq 8); do
        case "$(said)" in "$1"*) key KEYCODE_ENTER; return 0 ;; esac
        key KEYCODE_DPAD_DOWN
        sleep 0.5
    done
    return 1
}
hold $FIELD_X $FIELD_Y
check "a long press in the field opens the edit menu" '[ "$(field open)" = 1 ]'
shot 3-field-keyboard
choose Cut || true
check "Cut takes the word" '[ "$(text_now)" = "" ] && [ "$(field open)" = 0 ]'
hold $FIELD_X $FIELD_Y
until_state '[ "$(field open)" = 1 ]' || true
choose Paste || true
check "Paste brings it back" '[ "$(text_now)" = hello ]'
hold $FIELD_X $FIELD_Y
until_state '[ "$(field open)" = 1 ]' || true
choose Copy || true
check "Copy leaves the text" '[ "$(text_now)" = hello ] && [ "$(field open)" = 0 ]'

# A row just above the soft keyboard (its top edge is near y=1500). The press takes the focus from the field, so
# the keyboard may already be gone when the menu is placed: then the menu belongs below the finger, else above
# it. Either way a tap on its entry has to reach it. (The flip itself is held headless in ctxpress_main.fi.)
open_keyboard
# the system reports the keyboard as shown before the app has its new visible edge; the placement needs that edge
check "the app knows where the keyboard begins" '[ "$(field bottom)" -gt 0 ] && [ "$(field bottom)" -lt "$((FULL_BOTTOM - KEYBOARD_MIN))" ]'
R=$(field runs)
hold $ROW_X $LOW_ROW_Y
check "a long press above the keyboard opens" '[ "$(field open)" = 1 ]'
shot 4-above-keyboard
if [ "$(field opened)" -lt "$((FULL_BOTTOM - KEYBOARD_MIN))" ]; then
    echo "  (placed with the keyboard up: above the finger)"
    ENTRY_Y=$((LOW_ROW_Y - 50))
else
    echo "  (the keyboard had left: below the finger)"
    ENTRY_Y=$((LOW_ROW_Y + 70))
fi
tap $((ROW_X + 80)) $ENTRY_Y
check "the entry takes a tap where the menu was placed" '[ "$(field runs)" -gt "$R" ]'
echo "CTXMENU ANDROID: $((TOTAL - FAILED))/$TOTAL cases hold"
exit "$((FAILED > 0))"
