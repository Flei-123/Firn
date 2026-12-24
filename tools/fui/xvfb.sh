# SPDX-License-Identifier: MPL-2.0
# Sourced by the live tests (POSIX sh): a private Xvfb that is ready when the call returns.
#
#     start_xvfb <scratch dir> <WxHxD> [more Xvfb options]
#
# Sets XPID and exports DISPLAY; returns 1 when the server did not come up.
# The server picks a free display and reports its number once it accepts clients:
# a fixed display collides with parallel runs, a fixed sleep is too short on a loaded server.
start_xvfb() {
    _xvfb_dir=$1
    _xvfb_screen=$2
    shift 2
    : > "$_xvfb_dir/disp"
    Xvfb -displayfd 3 -screen 0 "$_xvfb_screen" -nolisten tcp "$@" 3>"$_xvfb_dir/disp" >/dev/null 2>&1 &
    XPID=$!
    _xvfb_left=600
    while [ ! -s "$_xvfb_dir/disp" ]; do
        [ "$_xvfb_left" -gt 0 ] || return 1
        sleep 0.1
        _xvfb_left=$((_xvfb_left - 1))
    done
    DISPLAY=":$(cat "$_xvfb_dir/disp")"
    export DISPLAY
}
