#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
SDK=${SDK:-/root/android-sdk}
AVD=${AVD:-screenf}
AVD_TEMPLATE=${AVD_TEMPLATE:-a31e}
EMU_PORT=${EMU_PORT:-5588}
ADB_PORT=${ADB_PORT:-5095}
BOOT_POLLS=200
# -gpu mode: swiftshader_indirect draws no GLES 3 terrain, checks of 3D programs need angle_indirect
EMU_GPU=${EMU_GPU:-swiftshader_indirect}
# "-no-audio" by default; set empty (or "-audio none") for checks that need the guest's sound device
EMU_AUDIO=${EMU_AUDIO--no-audio}
BOOT_POLL_SECONDS=3
SCREEN_SIZE=1080x2400
SCREEN_DENSITY=420
ADBX="$SDK/platform-tools/adb -P $ADB_PORT"
SER=emulator-$EMU_PORT
ADB="$ADBX -s $SER"
AVDHOME=$HOME/.android/avd
EMU_LOCK=/tmp/firn-emulator-$EMU_PORT.lock
EMU_LOCK_WAIT=3600
EMU_WORK=""
EMU_PID=""

# false on a machine without SDK, AVD template or KVM: the device gates then report "not testable"
emu_available() {
    [ -x "$SDK/emulator/emulator" ] && [ -d "$AVDHOME/$AVD_TEMPLATE.avd" ] && [ -w /dev/kvm ]
}

emu_wait_boot() {
    for _ in $(seq $BOOT_POLLS); do
        [ "$($ADB shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && return 0
        sleep $BOOT_POLL_SECONDS
    done
    return 1
}

emu_start() {
    # One AVD on one port for the whole machine: a second gate would install into, type into and finally kill the
    # first one's emulator. The lock is held until this script exits; children must not inherit it (9>&-).
    exec 9>"$EMU_LOCK"
    flock -w $EMU_LOCK_WAIT 9 || return 1
    EMU_WORK=$(mktemp -d)
    mkdir -p "$AVDHOME/$AVD.avd"
    sed -e "s/$AVD_TEMPLATE/$AVD/g" "$AVDHOME/$AVD_TEMPLATE.avd/config.ini" >"$AVDHOME/$AVD.avd/config.ini"
    printf 'avd.ini.encoding=UTF-8\npath=%s/%s.avd\npath.rel=avd/%s.avd\ntarget=android-35\n' "$AVDHOME" "$AVD" "$AVD" >"$AVDHOME/$AVD.ini"
    $ADBX start-server >/dev/null 2>&1 9>&-
    ANDROID_ADB_SERVER_PORT=$ADB_PORT ANDROID_SDK_ROOT=$SDK ANDROID_AVD_HOME=$AVDHOME \
        "$SDK/emulator/emulator" -avd $AVD -port $EMU_PORT -no-window $EMU_AUDIO -no-boot-anim -no-snapshot \
        -wipe-data -gpu "$EMU_GPU" >"$EMU_WORK/emu.log" 2>&1 9>&- &
    EMU_PID=$!
    emu_wait_boot
    $ADB shell wm size $SCREEN_SIZE >/dev/null
    $ADB shell wm density $SCREEN_DENSITY >/dev/null
}

emu_stop() {
    # only the script that started the emulator may stop it: a failed start runs this trap too
    [ -n "$EMU_PID" ] || return 0
    # callers run this from an EXIT trap under set -e: a process that is already gone must not fail the gate
    $ADB emu kill >/dev/null 2>&1 || true
    sleep 2
    kill $EMU_PID 2>/dev/null || true
    $ADBX kill-server >/dev/null 2>&1 || true
    rm -rf "$AVDHOME/$AVD.avd" "$AVDHOME/$AVD.ini" "$EMU_WORK"
}
