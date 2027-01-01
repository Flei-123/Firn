#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/swipe_check.sh -- finger scrolling on an emulator: swipes on a vertical
# scroll area, a horizontal scroll area and a text area (tools/android/swipe_app.fi logs "swipe v= h= t= ov= oh=").
# The finger is written into the touch device (tools/android/touchinject.fi; `adb shell input swipe` waits for the app
# between samples and arrives distorted on a loaded emulator). The app reports what arrived ("gesture moves= gap="); a
# distorted swipe is repeated, a wrong result of an intact one is not. Needs `adb root`.
#
#   bash tools/android/swipe_check.sh        (ADB, SERIAL, FIRNC from the env)
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
ADB=${ADB:-/root/android-sdk/platform-tools/adb}
[ -n "${SERIAL:-}" ] && ADB="$ADB -s $SERIAL"
PKG=org.firn.swipetest
INJECT=/data/local/tmp/touchinject
fail=0
INPUT_ATTEMPTS=20
INTACT_MOVES=3
INTACT_GAP_MS=40 # android's VelocityTracker takes a finger that stood this long as stopped: no fling then
. "$ROOT/tools/android/dismiss_anr.sh"
. "$ROOT/tools/android/state.sh"
ok()  { echo "   OK      $1"; }
bad() { echo "   FAILED  $1"; fail=1; }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }

echo "== 1. build the APK (x86_64) =="
export FIRNLIB=$ROOT/lib FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
bash tools/android/build.sh tools/android/swipe_app.fi --name "Swipe test" \
    --package $PKG --abi x86_64 2>&1 | tail -1
APK=$ROOT/build/android/swipe_test/swipe_test.apk
[ -f "$APK" ] || { echo "no APK"; exit 1; }
$ADB root >/dev/null 2>&1; sleep 2; $ADB wait-for-device
"$FIRNC" -o "$ROOT/build/android/touchinject" tools/android/touchinject.fi || exit 1
$ADB push "$ROOT/build/android/touchinject" $INJECT >/dev/null
# the virtual multi touch screen of the emulator
DEV=$($ADB shell getevent -lp 2>/dev/null | awk '/add device/ {d=$4} /virtio_input_multi_touch_1/ {print d; exit}' | tr -d '\r')
[ -n "$DEV" ] || { echo "no touch device"; exit 1; }
$ADB install -r "$APK" | tail -1
set_rotation 0 || echo "   FAILED  portrait rotation did not apply"
dismiss_anr
SIZE=$($ADB shell wm size | grep -o '[0-9]*x[0-9]*' | tail -1)
W=${SIZE%x*}; H=${SIZE#*x}
logged() { $ADB logcat -d -s firn:I 2>/dev/null; }
last() { logged | grep ' swipe v=' | tail -1; }
field() { last | grep -o " $1=-\?[0-9]*" | tail -1 | sed "s/ $1=//"; }
seen() { logged | grep ' swipe v=' | grep -c "$1"; }
gestures() { logged | grep -c 'gesture moves='; }
last_gesture() { logged | grep -o 'gesture moves=[0-9]* gap=-\?[0-9]*' | tail -1; }

restart() {
    $ADB logcat -c
    $ADB shell am force-stop $PKG
    start_app $PKG android.app.NativeActivity "[ -n \"\$(last)\" ]" || echo "   FAILED  the app did not start"
}

# one swipe in 1/1000 of the screen; false = it was lost or arrived distorted
gesture() { # x0 y0 x1 y1 ms
    local before moves gap
    before=$(gestures)
    $ADB shell $INJECT $DEV $(($1 * W / 1000)) $(($2 * H / 1000)) $(($3 * W / 1000)) $(($4 * H / 1000)) $5 $W $H
    until_state "[ \$(gestures) -gt $before ]" || return 1
    read -r moves gap < <(last_gesture | sed 's/[^0-9 -]//g')
    [ "$moves" -ge $INTACT_MOVES ] && [ "$gap" -le $INTACT_GAP_MS ]
}
# prepare: `true`, or `restart` where a lost swipe leaves a trace (a tap on the text area raises the keyboard over it)
arrived_swipe() { # prepare x0 y0 x1 y1 ms
    local try
    for try in $(seq $INPUT_ATTEMPTS); do
        $1
        gesture $2 $3 $4 $5 $6 && return 0
        echo "  (the swipe did not arrive intact: $(last_gesture), try $try)"
    done
    return 1
}
swipe() { # x0 y0 x1 y1 ms
    arrived_swipe true "$@" || return 1
    settled last
}
swipe_until() {
    local n=0 val
    while [ $n -lt 3 ]; do
        swipe "$3" "$4" "$5" "$6" "$7"
        val=$(field "$1")
        [ "${val:-0}" -gt "$2" ] && return 0
        n=$((n + 1))
    done
    return 1
}
swipe_to_top() {
    local n=0
    while [ $n -lt 6 ]; do
        swipe 500 250 500 600 300
        [ "$(field v)" = 0 ] && [ $n -ge 2 ] && return 0
        n=$((n + 1))
    done
    return 1
}
echo "== 2. start =="
restart
check "the app is alive" "$ADB shell pidof $PKG | grep >/dev/null -c ."

echo "== 3. vertical scroll area =="
swipe_until v 150 500 600 500 250 300
V=$(field v)
check "a swipe up scrolls the area (v=$V > 150)" "[ \"${V:-0}\" -gt 150 ]"
sleep 1
V2=$(field v)
check "the swipe leaves a fling or at least stays put" "[ \"${V2:-0}\" -ge \"${V:-0}\" ]"
swipe_to_top
check "swiping back reaches the top" "[ \"$(field v)\" = 0 ]"

echo "== 4. rubber band at the top =="
$ADB logcat -c
for dur in 600 900 600; do
    arrived_swipe true 500 250 500 700 $dur
    settled last
    [ "$(seen 'ov=-')" -gt 0 ] && break
done
check "pulling past the top stretched the band (ov < 0 was logged)" "[ $(seen 'ov=-') -gt 0 ]"
check "the band sprang back (ov = 0)" "[ \"$(field ov)\" = 0 ]"
check "the offset stays 0" "[ \"$(field v)\" = 0 ]"

echo "== 5. horizontal scroll area =="
# the row of cells sits at 781..816 of 1000 on the gate screen (1080x2400): the vertical area above it ends there
swipe_until h 150 800 800 200 800 300
HH=$(field h)
check "a sideways swipe scrolls the horizontal area (h=$HH > 150)" "[ \"${HH:-0}\" -gt 150 ]"
check "the vertical area did not move" "[ \"$(field v)\" = 0 ]"

echo "== 5b. on-screen keyboard =="
# without this an emulator with a hardware keyboard never shows the on-screen one
$ADB shell settings put secure show_ime_with_hard_keyboard 1 >/dev/null 2>&1
keyboard_shown() { $ADB shell dumpsys input_method 2>/dev/null | grep 'mInputShown=true' >/dev/null; }
arrived_swipe restart 500 920 500 850 300
settled last
sleep 2
check "a swipe over a text field does not open the keyboard" "! keyboard_shown"
$ADB shell input tap $((500 * W / 1000)) $((920 * H / 1000))
check "a tap on the text field opens it" "until_state keyboard_shown"

echo "== 6. text area =="
arrived_swipe restart 500 920 500 850 300
settled last
T=$(field t)
check "a swipe up scrolls the text area (t=$T > 20)" "[ \"${T:-0}\" -gt 20 ]"
check "the vertical area did not move" "[ \"$(field v)\" = 0 ]"

echo "== 6b. text area fling =="
fling_attempt() {
    arrived_swipe restart 500 925 500 835 $1 >&2
    settled last
    $ADB logcat -d -v epoch -s firn:I 2>/dev/null | grep ' swipe v=' | awk '{
        t = ""; tm = ""
        for (i = 1; i <= NF; i++) {
            if ($i ~ /^t=/) t = substr($i, 3)
            if ($i ~ /^tm=/) tm = substr($i, 4)
        }
        if (tm == 1) {
            n++
            if (n == 1) { t0 = t; ms0 = $1 * 1000 }
            t1 = t; ms1 = $1 * 1000
        }
        last = t
    } END { printf "%d %d %d\n", n + 0, t1 - t0, ms1 - ms0 }'
}
FL_N=0; FL_DT=0; FL_MS=0
# a quick flick: its run-out is long enough to be seen in frames of a slow emulator
for dur in 100 150 100 150; do
    read -r FL_N FL_DT FL_MS < <(fling_attempt $dur)
    echo "   INFO    swipe ${dur} ms: moving frames after lift=$FL_N, extra scroll=$FL_DT px over $FL_MS ms"
    [ "$FL_N" -ge 3 ] && [ "$FL_DT" -ge 8 ] && break
done
check "the text area keeps moving after the finger left (>= 3 frames, >= 8 px, got $FL_N / $FL_DT)" "[ $FL_N -ge 3 ] && [ $FL_DT -ge 8 ]"
check "the run-out lasts at least 80 ms (got $FL_MS)" "[ $FL_MS -ge 80 ]"
check "the run-out comes to rest (moving flag back to 0)" "[ \"\$($ADB logcat -d -s firn:I 2>/dev/null | grep ' swipe v=' | tail -1 | grep -o ' tm=[01]' | tail -1)\" = ' tm=0' ]"
check "the text area scrolled forward (t > 0)" "[ \"\$(field t)\" -gt 0 ]"

echo "== 6c. text area rubber band =="
for dur in 600 900 600; do
    arrived_swipe restart 500 921 500 942 $dur
    settled last
    [ "$(seen 'to=-')" -gt 0 ] && break
done
check "pulling the text area past its top stretched the band (to < 0 was logged)" "[ $(seen 'to=-') -gt 0 ]"
check "the text area band sprang back (to = 0)" "[ \"$(field to)\" = 0 ]"
check "the text area stays at its top (t = 0)" "[ \"$(field t)\" = 0 ]"

echo "== 7. no crash =="
check "the process is alive" "$ADB shell pidof $PKG | grep >/dev/null -c ."

[ $fail -eq 0 ] && echo "SWIPE PASSED" || echo "SWIPE FAILED"
exit $fail
