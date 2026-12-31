#!/usr/bin/env bash
# tools/mc/wait_display.sh <number>... -- returns once the X server on every :<number> answers (exit 1 after 60 s).
# Call it after starting Xvfb in the background: on a loaded machine the server is not up after a fixed sleep and the
# first client fails with "cannot open the display". Display numbers come from pick_display.sh.
for n in "$@"; do
    for i in $(seq 1 600); do
        DISPLAY=:$n xdotool getdisplaygeometry >/dev/null 2>&1 && continue 2
        sleep 0.1
    done
    echo "  FAIL  no X server answers on :$n" >&2
    exit 1
done
