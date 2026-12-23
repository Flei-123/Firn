# SPDX-License-Identifier: MPL-2.0
# Shared by `fui run` and `fui dev`: arguments and how a finished build is started.

launch_parse_args() {
    DIR=.
    TARGET=native
    OPT_OVERRIDE=""
    APP_ARGS=()
    while [ $# -gt 0 ]; do
        case "$1" in
            --target) TARGET=${2:?--target needs a value}; shift 2 ;;
            --opt) OPT_OVERRIDE=${2:?--opt needs a value}; shift 2 ;;
            --) shift; APP_ARGS=("$@"); break ;;
            -*) fui_die 2 "unknown option '$1'" ;;
            *) DIR=$1; shift ;;
        esac
    done
    TARGET=$(fui_canonical_targets "$TARGET")
    case "$TARGET" in
        native|web) ;;
        *) fui_die 2 "--target must be native or web" ;;
    esac
}

# Builds DIR for TARGET into the given folder by calling `fui build`, so a failing build stays in its own process.
launch_build() {
    local out=$1
    "$FUI_CLI/fui" build "$APP_DIR" --targets "$TARGET" --out "$out" ${OPT_OVERRIDE:+--opt "$OPT_OVERRIDE"}
}
