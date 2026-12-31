#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/ctxmenu_input.sh -- source this after state.sh, with PKG set: the state line of ctxmenu_app.fi and
# inputs that are confirmed to have arrived. An input is sent again only when the app's report proves that it got
# lost or arrived in another shape; an input that arrived and did the wrong thing stays a failure.

# proven losses and distortions only, so more attempts cannot turn a fault green
ATTEMPTS=20
# fui.tap LONG_PRESS_MS: a press the app saw for this long is a long press, a shorter one is a tap
LONG_PRESS_MS=450

line() { $ADB logcat -d -s firn:I 2>/dev/null | grep ' ctx open=' | tail -1; }
report() { line | grep -o 'ctx .*'; }
# how the state got there, with the times of the log
history() { $ADB logcat -d -s firn:I 2>/dev/null | grep ' ctx open=' | tail -6 | sed 's/^[^ ]* \([^ ]*\).*\(ctx .*\)/    \1 \2/'; }
field() { line | grep -o " $1=-\?[0-9]*" | cut -d= -f2; }
text_now() { line | sed -n 's/.* text=\[\(.*\)\] say=.*/\1/p'; }
said() { line | sed -n 's/.* say=\[\(.*\)\].*/\1/p'; }

# the shape the app saw of the latest gesture; a slow tap that still opened no menu did what a tap does
is_tap() { [ "$(field hold)" -lt $LONG_PRESS_MS ] || [ "$(field open)" = 0 ]; }
reports() { $ADB logcat -d -s firn:I 2>/dev/null | grep ' ctx open='; }
# The system bars of a starved emulator can leave for a moment: the window grows past its normal edge and the app
# rightly closes the menu. A keyboard only ever shrinks it, so this cannot hide a fault around the keyboard.
bars_left() {
    local bottoms bottom
    bottoms=$(reports | tail -n +$((REPORTS_BEFORE + 1)) | grep -o ' bottom=[0-9]*' | cut -d= -f2)
    for bottom in $bottoms; do
        [ "$bottom" -le "${FULL_BOTTOM:-$bottom}" ] || return 0
    done
    return 1
}
# a long press the app had a tick for after the delay: a missing menu is then its own fault
is_long_press() {
    [ "$(field open)" = 1 ] && return 0
    ! bars_left && [ "$(field ticked)" -ge $LONG_PRESS_MS ]
}
# A drag has to leave the slop before the press turns long; a menu that came up sooner than a long press without
# any movement is the app's fault and not a stall.
is_drag() {
    local drag opened
    drag=$(field drag)
    opened=$(field opened_ms)
    if [ "$drag" -ge 0 ]; then [ "$drag" -lt $LONG_PRESS_MS ]; return; fi
    [ "$opened" -ge 0 ] && [ "$opened" -lt $LONG_PRESS_MS ]
}

# puts the app back when a distorted gesture left a menu behind
close_menu() {
    [ "$(field open)" = 1 ] || return 0
    $ADB shell input keyevent KEYCODE_ESCAPE
    until_state '[ "$(field open)" = 0 ]'
}

# `input` injects the next event only once the app has taken the previous one, so a slow frame stretches a gesture.
# gesture <shape> <input args...>. PREPARE (optional) restores the starting position before every attempt, since a
# distorted one may have moved the list. BASE_CLICKS/BASE_RUNS/BASE_SCROLL: the state before the attempt that counted.
gesture() {
    local shape=$1 try downs
    shift
    for try in $(seq $ATTEMPTS); do
        wait_focus $PKG || return 1
        ${PREPARE:-true} || return 1
        # an app still busy with the last step takes the down late and the gesture comes out distorted
        settled report || return 1
        downs=$(field downs)
        REPORTS_BEFORE=$(reports | wc -l)
        BASE_CLICKS=$(field clicks)
        BASE_RUNS=$(field runs)
        BASE_SCROLL=$(field scroll)
        $ADB shell input "$@"
        if ! until_state '[ "$(field downs)" -gt "$downs" ] && [ "$(field hold)" -ge 0 ]'; then
            echo "  (the gesture did not arrive, attempt $try)"
            continue
        fi
        $shape && return 0
        echo "  (not $shape for the app, attempt $try: hold=$(field hold) drag=$(field drag) opened_ms=$(field opened_ms))"
        close_menu || return 1
    done
    return 1
}

tap() { gesture is_tap tap "$1" "$2"; }
hold() { gesture is_long_press swipe "$1" "$2" "$1" "$2" 900; }
drag() { gesture is_drag swipe "$@"; }

# room for a drag in either direction, in the scroll units of the report
SCROLL_ROOM=200

# unchecked swipes that only move the list; a distorted one is repeated by the loop around it
fling() {
    $ADB shell input swipe "$@"
    settled field scroll && close_menu
}
to_list_start() {
    local try
    for try in $(seq $ATTEMPTS); do
        [ "$(field scroll)" = 0 ] && return 0
        fling 540 700 540 1900 100 || return 1
    done
    return 1
}
to_list_end() {
    local try
    for try in $(seq $ATTEMPTS); do
        [ "$(field scroll)" -ge $SCROLL_ROOM ] && return 0
        fling 540 1700 540 900 500 || return 1
    done
    return 1
}

# until_arrived <expected> <command...>: sends again only while the report did not change at all
until_arrived() {
    local expected=$1 try before
    shift
    for try in $(seq $ATTEMPTS); do
        wait_focus $PKG || return 1
        before=$(report)
        "$@"
        until_state "$expected" && return 0
        [ "$(report)" = "$before" ] || return 1
        echo "  (the input did not arrive, attempt $try)"
    done
    return 1
}

key() {
    local expected=$1
    shift
    until_arrived "$expected" $ADB shell input keyevent "$@"
}

# A right click of a real mouse (a virtual device through uinput). Its cursor starts in the middle of the screen.
right_click() {
    {
        echo '{"id":1,"command":"register","name":"fui test mouse","vid":6353,"pid":20199,"bus":"usb","configuration":[
          {"type":"UI_SET_EVBIT","data":["EV_KEY","EV_REL"]},{"type":"UI_SET_KEYBIT","data":["BTN_LEFT","BTN_RIGHT"]},
          {"type":"UI_SET_RELBIT","data":["REL_X","REL_Y"]}]}'
        # uinput has no ready signal: the delays give the system time to take up the new device
        echo '{"id":1,"command":"delay","duration":1500}'
        echo '{"id":1,"command":"inject","events":["EV_REL","REL_X",1,"EV_SYN","SYN_REPORT",0]}'
        echo '{"id":1,"command":"delay","duration":200}'
        echo '{"id":1,"command":"inject","events":["EV_KEY","BTN_RIGHT",1,"EV_SYN","SYN_REPORT",0]}'
        echo '{"id":1,"command":"delay","duration":100}'
        echo '{"id":1,"command":"inject","events":["EV_KEY","BTN_RIGHT",0,"EV_SYN","SYN_REPORT",0]}'
        echo '{"id":1,"command":"delay","duration":1500}'
    } | $ADB shell uinput -
}
