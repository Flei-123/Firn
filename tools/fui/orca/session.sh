#!/bin/sh
# Runs INSIDE the container: X server, session bus, accessibility bus, Orca, then the app and the driver.
#   session.sh <app-binary> <out-dir> <driver.py>
set -u
APP=$1 OUT=$2 DRIVER=$3
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run DISPLAY=:99 LANG=C.UTF-8
mkdir -p "$HOME" "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
# a log left by the session before would pass for "Orca is ready" and be read at the wrong offset
rm -f "$OUT/orca.log" "$OUT/app.log"
Xvfb :99 -screen 0 1280x900x24 -nolisten tcp >"$OUT/xvfb.log" 2>&1 &
i=0
while ! xdpyinfo >/dev/null 2>&1 && [ $i -lt 300 ]; do sleep 0.1; i=$((i + 1)); done
DBUS_SESSION_BUS_ADDRESS="$(dbus-daemon --session --fork --print-address)"
export DBUS_SESSION_BUS_ADDRESS
# the launcher owns org.a11y.Bus, starts the accessibility bus and, through it, at-spi2-registryd
/usr/libexec/at-spi-bus-launcher --launch-immediately --screen-reader=1 --a11y=1 >"$OUT/launcher.log" 2>&1 &
sleep 2
python3 -I "$(dirname "$0")/orca_unbuffered.py" --debug-file="$OUT/orca.log" >"$OUT/orca.out" 2>&1 &
i=0
while ! grep -q "SPEECH OUTPUT: 'Screen reader on" "$OUT/orca.log" 2>/dev/null && [ $i -lt 1200 ]; do sleep 0.1; i=$((i + 1)); done
FUI_ATSPI=1 FUI_ATSPI_EXTRA=1 "$APP" >"$OUT/app.log" 2>&1 &
APID=$!
python3 -I "$DRIVER" "$OUT"
R=$?
kill "$APID" 2>/dev/null
exit $R
