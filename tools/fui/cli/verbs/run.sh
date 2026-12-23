# SPDX-License-Identifier: MPL-2.0
. "$FUI_CLI/lib/manifest.sh"
. "$FUI_CLI/lib/launch.sh"

# `exec` keeps the pid: killing `fui run` kills the app or the server, nothing is left behind.
verb_run() {
    launch_parse_args "$@"
    fui_require_firnc
    export FIRNC
    manifest_load "$DIR"
    local out=$APP_DIR/dist
    launch_build "$out" || exit $?
    if [ "$TARGET" = web ]; then
        exec python3 -I "$FUI_CLI/lib/serve.py" "$out/web"
    fi
    FUI_DATA_DIR="$out/native/data" exec "$out/native/$APP_PACKAGE" ${APP_ARGS[@]+"${APP_ARGS[@]}"}
}
