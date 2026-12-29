# SPDX-License-Identifier: MPL-2.0
# Private session bus for the AT-SPI gates (source this file).
#   start_private_bus <dir>   -> DPID, BUS (the address); returns 1 with the daemon's message

start_private_bus() {
    BUS="unix:path=$1/bus"
    # --fork returns only once the bus is listening, so no timed wait that a loaded server can miss
    if ! dbus-daemon --session --fork --address="$BUS" --print-pid=3 3>"$1/dbus.pid" 2>"$1/dbus.log"; then
        sed 's/^/  dbus-daemon: /' "$1/dbus.log"
        return 1
    fi
    DPID="$(cat "$1/dbus.pid")"
}
