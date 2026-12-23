# SPDX-License-Identifier: MPL-2.0
. "$FUI_CLI/lib/manifest.sh"
. "$FUI_CLI/lib/launch.sh"
. "$FUI_CLI/lib/devloop.sh"

verb_dev() {
    launch_parse_args "$@"
    command -v python3 >/dev/null || [ "$TARGET" != web ] || fui_die 4 "python3 not found (needed for --target web)"
    fui_require_firnc
    export FIRNC
    manifest_load "$DIR"
    devloop_run
}
