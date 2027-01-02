#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/clipshare_check.sh -- copy and paste between TWO apps on an x86_64 emulator: the program of
# tools/fui/clipshare/main.fi installed twice, driven with real taps and key combinations.
#
#   bash tools/android/clipshare_check.sh            (starts its own emulator; CTX_BOOTED=1 uses a running one)
# Exit 0 = every case holds; 77 = no emulator.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/android/emulator.sh
. tools/android/dismiss_anr.sh
. tools/android/state.sh

emu_available || { echo "CLIPSHARE ANDROID: no emulator -- not testable"; exit 77; }
A=org.firn.clipa
B=org.firn.clipb
FAILED=0
TOTAL=0
W=$(mktemp -d)
trap 'emu_stop; rm -rf "$W"' EXIT
export FIRNLIB="$PWD/lib" FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
for pkg in $A $B; do
    bash tools/android/build.sh tools/fui/clipshare/main.fi --name "${pkg##*.}" --package $pkg --abi x86_64 \
        --out "$W/$pkg.apk" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; echo "CLIPSHARE ANDROID: build failed"; exit 1; }
done
[ -n "${CTX_BOOTED:-}" ] || emu_start || { echo "CLIPSHARE ANDROID: the emulator did not boot"; exit 2; }
for pkg in $A $B; do $ADB install -r "$W/$pkg.apk" >/dev/null; done

report() { $ADB logcat -d --pid="$($ADB shell pidof "$1" | tr -d '\r')" -s CLIP:I 2>/dev/null | tr -d '\r'; }
# the octets of field $2 of app $1, as the app last logged them
held() { report "$1" | sed -n "s/.*CLIP *: F $2 *//p" | tail -n 1; }
hex() { printf '%b' "$1" | od -An -tx1 | tr -d ' \n'; }

check() {
    TOTAL=$((TOTAL + 1))
    if until_state "$2"; then echo "$1: ok"; else echo "$1: FAIL"; show_fields; FAILED=$((FAILED + 1)); fi
}

# what both apps hold when a case fails: tells a lost tap or key from a wrong clipboard
show_fields() {
    local pkg k
    for pkg in $A $B; do
        for k in 0 1 2; do echo "    ${pkg##*.} field $k: $(held $pkg $k)"; done
    done
}

switch_to() {
    start_app "$1" android.app.NativeActivity "report $1 | grep >/dev/null -c READY"
}

# the app logs places below the status bar, `input tap` counts from the top of the screen
status_bar() {
    $ADB shell dumpsys window displays | sed -n 's/.*type=statusBars frame=\[0,0\]\[[0-9]*,\([0-9]*\)\].*/\1/p' | head -n 1
}

tap_field() {
    local x y
    wait_shown "$1" || true
    read -r x y <<<"$(report "$1" | sed -n "s/.*CLIP *: BOX $2 //p" | tail -n 1)"
    $ADB shell input tap "$x" $((y + $(status_bar)))
    sleep 1
}

ctrl() { $ADB shell input keycombination KEYCODE_CTRL_LEFT "KEYCODE_$1"; sleep 1; }

# A loaded emulator drops touches and keys (a system dialog takes the window). An input is sent again only while the
# field is still empty, the proof that nothing arrived: a wrong text stays a failure.
ATTEMPTS=4
# fill <package> <field> <command that types or pastes into it>
fill() {
    local try
    for try in $(seq $ATTEMPTS); do
        tap_field "$1" "$2"
        eval "$3"
        STATE_TIMEOUT=5 until_state "[ -n \"\$(held $1 $2)\" ]" && return 0
        echo "  (nothing arrived in ${1##*.} field $2, attempt $try)"
    done
}

type_two_lines() {
    $ADB shell input text one
    $ADB shell input keyevent KEYCODE_ENTER
    $ADB shell input text two
}

switch_to $A
fill $A 0 '$ADB shell input text fromA'
check "A holds what was typed" '[ "$(held $A 0)" = "$(hex fromA)" ]'
ctrl A
ctrl C
switch_to $B
fill $B 0 'ctrl V'
check "Ctrl+C in app A, Ctrl+V in app B" '[ "$(held $B 0)" = "$(hex fromA)" ]'

fill $B 1 type_two_lines
check "B holds two typed lines" '[ "$(held $B 1)" = "$(hex "one\ntwo")" ]'
ctrl A
ctrl X
check "Ctrl+X in B empties the multi-line field" '[ -z "$(held $B 1)" ]'
switch_to $A
fill $A 1 'ctrl V'
check "two lines arrive in app A" '[ "$(held $A 1)" = "$(hex "one\ntwo")" ]'

fill $A 2 '$ADB shell input text secret'
ctrl A
ctrl C
ctrl X
check "a password field keeps its text on Ctrl+X" '[ "$(held $A 2)" = "$(hex secret)" ]'
switch_to $B
# the paste must bring the two lines cut before (on one line here): not the password, and not nothing
fill $B 2 'ctrl V'
check "the password did not reach the clipboard" '[ "$(held $B 2)" = "$(hex "one\ntwo" | sed s/0a/20/)" ]'

echo "CLIPSHARE ANDROID: $((TOTAL - FAILED))/$TOTAL cases hold"
exit "$((FAILED > 0))"
