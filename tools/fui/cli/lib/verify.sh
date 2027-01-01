# SPDX-License-Identifier: MPL-2.0
# Verification of a finished build: pixel gate native against web, emulator smoke for Android.
. "$FUI_ROOT/tools/wasm/weblib.sh"
. "$FUI_CLI/lib/verify_android.sh"

verify_has() {
    [[ " $1 " == *" $2 "* ]]
}

verify_require_targets() {
    local targets=$1
    if verify_has "$targets" native && verify_has "$targets" web; then return 0; fi
    verify_has "$targets" android && ! verify_has "$targets" native && ! verify_has "$targets" web && return 0
    fui_die 2 "verification needs the targets native and web, or android"
}

verify_native_shots() {
    local theme
    for theme in light dark; do
        FUI_DATA_DIR="$OUT/native/data" "$OUT/native/$APP_PACKAGE" --theme "$theme" --size "$APP_SIZE" \
            --shot "$OUT/verify/native-$theme.png" >/dev/null || fui_die 1 "native shot failed ($theme)"
    done
}

# Runs before anything is built, so a missing tool is reported in seconds.
verify_check_tools() {
    local targets=$1
    if verify_has "$targets" web; then
        command -v chromium >/dev/null || fui_die 4 "chromium not found (needed for --verify)"
        command -v python3 >/dev/null || fui_die 4 "python3 not found (needed for --verify)"
        python3 -I -c 'import numpy, PIL, websocket' 2>/dev/null \
            || fui_die 4 "python3 modules numpy, PIL and websocket are needed for --verify"
    fi
    ! verify_has "$targets" android || verify_android_check_tools
}

verify_require_build() {
    local targets=$1
    if verify_has "$targets" web; then
        [ -x "$OUT/native/$APP_PACKAGE" ] && [ -f "$OUT/web/index.html" ] \
            || fui_die 1 "no native+web build in $OUT (run: fui build --targets native,web)"
    fi
    if verify_has "$targets" android; then
        [ -f "$(verify_android_apk)" ] || fui_die 1 "no $(verify_android_apk) (run: fui build --targets android)"
    fi
}

verify_web() {
    verify_native_shots
    web_shot "$OUT/web" index.html "$OUT/verify/web.png" "$APP_W" "$APP_H" "$OUT/verify/chrome.log" \
        || { cat "$OUT/verify/chrome.log" >&2; fui_die 3 "no web screenshot for $APP_PACKAGE"; }
    python3 -I "$FUI_ROOT/tools/wasm/screencmp.py" "$LIMIT" "$APP_PACKAGE" "$OUT/verify/web.png" \
        "$OUT/verify/native-light.png" "$OUT/verify/native-dark.png" || fui_die 3 "pixel gate failed for $APP_PACKAGE"
}

verify_run() {
    local targets=$1
    mkdir -p "$OUT/verify"
    ! verify_has "$targets" web || verify_web
    ! verify_has "$targets" android || verify_android_smoke
}
