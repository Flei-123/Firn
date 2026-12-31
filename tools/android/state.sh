#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/state.sh -- source this after emulator.sh and dismiss_anr.sh: waiting for a state instead of a time.
# Conditions are shell text, evaluated again until they hold.

# generous on purpose: a loaded emulator needs seconds for one input; a passing wait returns at once
STATE_TIMEOUT=30
STATE_POLL=0.2
# a cold start on a loaded emulator can outlast one wait, or be dropped: ask again
START_ATTEMPTS=4

until_state() {
    local deadline=$((SECONDS + STATE_TIMEOUT))
    while [ "$SECONDS" -lt "$deadline" ]; do
        eval "$1" && return 0
        sleep $STATE_POLL
    done
    return 1
}

# prints_line <pattern> <command...>. Never `command | grep -q`: under pipefail grep leaving early fails the command
# with SIGPIPE and a match reads as none.
prints_line() {
    local pattern=$1 out
    shift
    out=$("$@" 2>/dev/null) || return 1
    grep -q -- "$pattern" <<<"$out"
}

app_focused() { prints_line "mCurrentFocus=.* $1/" $ADB shell dumpsys window; }

# Input only reaches the app while its window has the focus; a system dialog of a loaded emulator takes it away.
wait_focus() { until_state "app_focused $1 || { dismiss_anr; false; }"; }

# A fresh start has the focus while the splash screen still covers it and swallows touches.
app_shown() { app_focused "$1" && ! prints_line "Splash Screen $1" $ADB shell dumpsys window windows; }
wait_shown() { until_state "app_shown $1 || { dismiss_anr; false; }"; }

# start_app <package> <activity> <ready condition>
start_app() {
    local try
    for try in $(seq $START_ATTEMPTS); do
        $ADB shell am start -n "$1/$2" >/dev/null 2>&1 || true
        wait_shown "$1" && until_state "$3" && return 0
        echo "  (the app is not ready yet, attempt $try)"
    done
    return 1
}

# until the output of "$@" stayed the same for a second (a fling, a keyboard or a relayout has ended)
settled() {
    local deadline=$((SECONDS + STATE_TIMEOUT)) last now
    last=$("$@")
    while [ "$SECONDS" -lt "$deadline" ]; do
        sleep 1
        now=$("$@")
        [ "$now" = "$last" ] && return 0
        last=$now
    done
    return 1
}
