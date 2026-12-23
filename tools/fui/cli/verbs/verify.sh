# SPDX-License-Identifier: MPL-2.0
. "$FUI_CLI/verbs/build.sh"

VERIFY_DEFAULT_TARGETS="native web"

verb_verify() {
    build_parse_args "$@"
    fui_require_firnc
    manifest_load "$DIR"
    LIMIT=${LIMIT:-$APP_LIMIT}
    OUT=$(realpath -m "${OUT:-$APP_DIR/dist}")
    local targets=$VERIFY_DEFAULT_TARGETS
    [ -z "$TARGETS" ] || targets=$(fui_canonical_targets "${TARGETS//,/ }")
    verify_require_targets "$targets"
    verify_check_tools "$targets"
    verify_require_build "$targets"
    verify_run "$targets"
    fui_info "verified: $OUT"
}
