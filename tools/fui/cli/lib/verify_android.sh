# SPDX-License-Identifier: MPL-2.0
# Android verification: install and start the APK on an emulator (tools/android/screensmoke.sh).
. "$FUI_ROOT/tools/android/emulator.sh"

# The emulator of tools/android is x86_64; an `--abi both` APK contains it too.
VERIFY_ANDROID_ABI=x86_64

verify_android_apk() {
    echo "$OUT/android/$APP_PACKAGE-${ANDROID_ABI:-$VERIFY_ANDROID_ABI}.apk"
}

verify_android_check_tools() {
    local tool
    [ "${ANDROID_ABI:-$VERIFY_ANDROID_ABI}" != arm64 ] || fui_die 2 "the emulator smoke needs --abi x86_64 or both"
    for tool in "$SDK/emulator/emulator" "$SDK/platform-tools/adb"; do
        [ -x "$tool" ] || fui_die 4 "$tool not found (needed to verify android, set SDK)"
    done
    [ -f "$AVDHOME/$AVD_TEMPLATE.avd/config.ini" ] \
        || fui_die 4 "emulator template '$AVD_TEMPLATE' not found (needed to verify android, set AVD_TEMPLATE)"
}

verify_android_smoke() {
    bash "$FUI_ROOT/tools/android/screensmoke.sh" "$(verify_android_apk)" "$APP_ANDROID_ID" "$OUT/verify" \
        || fui_die 3 "android smoke failed for $APP_PACKAGE"
}
