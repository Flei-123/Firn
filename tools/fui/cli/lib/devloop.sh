# SPDX-License-Identifier: MPL-2.0
# `fui dev`: poll the sources, rebuild on change, restart the app (native) or refresh the served folder (web).
# A failed build keeps the previous program running.

DEV_POLL_SECONDS=0.5
DEV_APP_PID=""
DEV_SERVER_PID=""
DEV_TMP=""

devloop_stamp() {
    find "$APP_DIR" "$APP_DATA_DIR" "$FIRNLIB/fui" \
        \( -path "$APP_DIR/dist" -o -name .git -o -name .firn \) -prune -o \
        -type f \( -name '*.fi' -o -name fui.app -o -name firn.package -o -path "$APP_DATA_DIR/*" \) \
        -printf '%p %T@ %s\n' 2>/dev/null | sort | cksum
}

devloop_stop_app() {
    [ -n "$DEV_APP_PID" ] || return 0
    kill "$DEV_APP_PID" 2>/dev/null
    wait "$DEV_APP_PID" 2>/dev/null
    DEV_APP_PID=""
}

devloop_cleanup() {
    devloop_stop_app
    [ -z "$DEV_SERVER_PID" ] || kill "$DEV_SERVER_PID" 2>/dev/null
    rm -rf "$DEV_TMP"
}

# The new build goes to its own folder first: a running binary cannot be overwritten (ETXTBSY).
devloop_publish_native() {
    devloop_stop_app
    rm -rf "$DEV_TMP/live"
    mv "$DEV_TMP/next/native" "$DEV_TMP/live"
    FUI_STATE="$DEV_TMP/app.state" FUI_DATA_DIR="$DEV_TMP/live/data" \
        "$DEV_TMP/live/$APP_PACKAGE" ${APP_ARGS[@]+"${APP_ARGS[@]}"} &
    DEV_APP_PID=$!
    fui_info "dev: started $APP_PACKAGE (pid $DEV_APP_PID)"
}

devloop_publish_web() {
    mkdir -p "$DEV_TMP/live"
    cp -r "$DEV_TMP/next/web/." "$DEV_TMP/live/"
    if [ -n "$DEV_SERVER_PID" ]; then
        fui_info "dev: web build updated, reload the page"
        return 0
    fi
    python3 -I "$FUI_CLI/lib/serve.py" "$DEV_TMP/live" &
    DEV_SERVER_PID=$!
}

devloop_rebuild() {
    rm -rf "$DEV_TMP/next"
    if launch_build "$DEV_TMP/next"; then
        "devloop_publish_$TARGET"
    else
        fui_info "dev: build failed, waiting for the next change"
    fi
}

devloop_run() {
    local last="" now
    DEV_TMP=$(mktemp -d "${TMPDIR:-/tmp}/fuidev.XXXXXX") || fui_die 1 "cannot create a temporary folder"
    # Background children of a script ignore SIGINT, so Ctrl+C has to reach them through these traps.
    trap devloop_cleanup EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM HUP
    while true; do
        now=$(devloop_stamp)
        if [ "$now" != "$last" ]; then
            # Settle: build only once two looks agree, an editor may still be writing.
            sleep "$DEV_POLL_SECONDS"
            [ "$(devloop_stamp)" = "$now" ] || continue
            last=$now
            devloop_rebuild
        fi
        sleep "$DEV_POLL_SECONDS"
    done
}
