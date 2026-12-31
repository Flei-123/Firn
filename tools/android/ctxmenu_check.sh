#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/ctxmenu_check.sh [shot-dir] -- the context menu on an x86_64 emulator with real input:
# long press, swipe, key and mouse requests, the edit menu of a text field, the soft keyboard.
# Every step waits for the state the app reports (ctxmenu_input.sh), never for a fixed time.
#
#   bash tools/android/ctxmenu_check.sh            (starts its own emulator)
#   CTX_BOOTED=1 bash tools/android/ctxmenu_check.sh   (uses the one that runs)
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
. tools/android/dismiss_anr.sh
. tools/android/state.sh
. tools/android/ctxmenu_input.sh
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
check() {
    TOTAL=$((TOTAL + 1))
    if until_state "$2"; then echo "$1: OK"; return; fi
    echo "$1: FAIL ($(report))"
    FAILED=$((FAILED + 1))
    history
}
# A gesture or key that never got through fails in the check that follows it.
shot() { $ADB exec-out screencap -p >"$SHOTS/$1.png"; }

ROW_X=540
# the right end of a row: ctxmenu_probe.fi stalls on a touch there
STALL_ROW_X=1000
ROW_Y=1300
FIELD_X=200
FIELD_Y=163
KEYBOARD_MIN=400
LOW_ROW_Y=1470

$ADB logcat -c
start_app $PKG android.app.NativeActivity '[ -n "$(line)" ]' && settled report \
    || { echo "CTXMENU ANDROID: the app did not start"; history; exit 1; }
tap $ROW_X $ROW_Y || true
check "a tap is a click" '[ "$(field clicks)" = "$((BASE_CLICKS + 1))" ]'
FULL_BOTTOM=$(field bottom)
# Where the window starts on the screen: the tap's position minus what the app saw. The report is in screen pixels.
ORIGIN_X=$((ROW_X - $(field px)))
ORIGIN_Y=$((ROW_Y - $(field py)))

# The app is busy for longer than a long press while the finger is already gone: the event times still say "tap".
CLICKS_BEFORE=$(field clicks)
until_arrived '[ "$(field clicks)" -gt "$CLICKS_BEFORE" ] || [ "$(field open)" = 1 ]' $ADB shell input tap $STALL_ROW_X $ROW_Y || true
settled report
check "a tap the app handles late is still a tap" '[ "$(field clicks)" = "$((CLICKS_BEFORE + 1))" ] && [ "$(field open)" = 0 ]'
close_menu || true

hold $ROW_X $ROW_Y || true
check "a long press opens the menu" '[ "$(field open)" = 1 ]'
check "lifting the finger neither clicks nor picks an entry" '[ "$(field clicks)" = "$BASE_CLICKS" ] && [ "$(field runs)" = 0 ]'
shot 1-long-press
key '[ "$(field open)" = 0 ]' KEYCODE_BACK || true
check "Back closes the menu and keeps the app" '[ "$(field open)" = 0 ] && [ -n "$($ADB shell pidof $PKG)" ]'

hold $ROW_X $ROW_Y || true
until_state '[ "$(field open)" = 1 ]' || true
key '[ "$(field open)" = 0 ]' KEYCODE_DPAD_DOWN KEYCODE_ENTER || true
check "the entry runs" '[ "$(field runs)" = 1 ] && [ "$(field open)" = 0 ]'
PREPARE=to_list_start drag $ROW_X 1700 $ROW_X 900 500 || true
check "a swipe scrolls" '[ "$(field scroll)" -gt "$BASE_SCROLL" ]'
check "a swipe opens no menu and clicks nothing" '[ "$(field open)" = 0 ] && [ "$(field clicks)" = "$BASE_CLICKS" ]'
settled field scroll
PREPARE=to_list_end drag $ROW_X 1100 $ROW_X 1500 1800 || true
check "a slow drag, longer than a long press, only scrolls" '[ "$(field scroll)" -lt "$BASE_SCROLL" ] && [ "$(field open)" = 0 ]'
to_list_start || true
C=$(field clicks)

until_arrived '[ "$(field open)" = 1 ]' right_click || true
check "the right mouse button opens the menu" '[ "$(field open)" = 1 ]'
check "the right button does not click" '[ "$(field clicks)" = "$C" ]'
shot 2-right-button
key '[ "$(field open)" = 0 ]' KEYCODE_ESCAPE || true
check "Escape closes it" '[ "$(field open)" = 0 ]'

# Tab moves the focus without a trace in the report, so it travels with the menu key
key '[ "$(field open)" = 1 ]' KEYCODE_TAB KEYCODE_MENU || true
check "the menu key opens the menu of the focused element" '[ "$(field open)" = 1 ]'
key '[ "$(field open)" = 0 ]' KEYCODE_ESCAPE || true
until_arrived '[ "$(field open)" = 1 ]' $ADB shell input keycombination KEYCODE_SHIFT_LEFT KEYCODE_F10 || true
check "Shift+F10 opens it too" '[ "$(field open)" = 1 ]'
key '[ "$(field open)" = 0 ]' KEYCODE_ESCAPE || true

keyboard_shown() { $ADB shell dumpsys input_method | grep >/dev/null -c mInputShown=true; }
# the system reports the keyboard as shown before the app has its new visible edge; the placement needs that edge
keyboard_up() { [ "$(field bottom)" -gt 0 ] && [ "$(field bottom)" -lt "$((FULL_BOTTOM - KEYBOARD_MIN))" ]; }
open_keyboard() {
    tap $FIELD_X $FIELD_Y || true
    check "the soft keyboard comes up" 'keyboard_shown && keyboard_up'
    settled field bottom
}
open_keyboard
until_arrived '[ "$(text_now)" = hello ]' $ADB shell input text hello || true
check "typing reaches the field" '[ "$(text_now)" = hello ]'
# picks the entry whose announcement starts with $1
choose() {
    local step prev
    for step in $(seq 8); do
        case "$(said)" in "$1"*) key '[ "$(field open)" = 0 ]' KEYCODE_ENTER; return ;; esac
        prev=$(said)
        key '[ "$(said)" != "$prev" ]' KEYCODE_DPAD_DOWN || return 1
    done
    return 1
}
hold $FIELD_X $FIELD_Y || true
check "a long press in the field opens the edit menu" '[ "$(field open)" = 1 ]'
shot 3-field-keyboard
choose Cut || true
check "Cut takes the word" '[ "$(text_now)" = "" ] && [ "$(field open)" = 0 ]'
hold $FIELD_X $FIELD_Y || true
until_state '[ "$(field open)" = 1 ]' || true
choose Paste || true
check "Paste brings it back" '[ "$(text_now)" = hello ]'
hold $FIELD_X $FIELD_Y || true
until_state '[ "$(field open)" = 1 ]' || true
choose Copy || true
check "Copy leaves the text" '[ "$(text_now)" = hello ] && [ "$(field open)" = 0 ]'

# A row just above the soft keyboard (its top edge is near y=1500). The press takes the focus from the field, so
# the keyboard may leave before or right after the menu is placed: the side of the finger is not fixed (the flip
# itself is held headless in ctxpress_main.fi). The menu has to be clear of the keyboard and take a tap where it is.
open_keyboard
check "the app knows where the keyboard begins" keyboard_up
hold $ROW_X $LOW_ROW_Y || true
check "a long press above the keyboard opens" '[ "$(field open)" = 1 ] && [ "$(field my)" -gt 0 ]'
# the keyboard may still be leaving: the entry is tapped where it is once nothing moves any more
menu_place() { echo "$(field bottom) $(field mx) $(field my)"; }
settled menu_place
shot 4-above-keyboard
ENTRY_X=$((ORIGIN_X + $(field mx)))
ENTRY_Y=$((ORIGIN_Y + $(field my)))
# above the finger there is always room; below it only once the keyboard had left when the menu came up
check "the menu is clear of the keyboard" '[ "$(field my)" -lt "$(field opened)" ] &&
    { [ "$ENTRY_Y" -lt "$LOW_ROW_Y" ] || [ "$(field opened)" -ge "$((FULL_BOTTOM - KEYBOARD_MIN))" ]; }'
tap $ENTRY_X $ENTRY_Y || true
check "the entry takes a tap where the menu was placed" '[ "$(field runs)" -gt "$BASE_RUNS" ]'
echo "CTXMENU ANDROID: $((TOTAL - FAILED))/$TOTAL cases hold"
exit "$((FAILED > 0))"
