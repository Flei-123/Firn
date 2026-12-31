#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# The stranger's path: package HEAD, install it into an empty HOME, reach a running console
# program, web API and fUi window within 5 minutes. publish.sh packages HEAD, not the work tree.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
. "$ROOT/tools/testkit/firnc.sh"
BUDGET_S=300
D=$(mktemp -d)
SERVER_PID=
trap 'kill $SERVER_PID 2>/dev/null; rm -rf "$D"' EXIT
H=$D/home
BIN=$H/.firn/bin
PASS=0
FAIL=0

check() {
    local name=$1
    shift
    if "$@" > "$D/out" 2>&1; then
        PASS=$((PASS + 1)); echo "ok   $name"
    else
        FAIL=$((FAIL + 1)); echo "FAIL $name"; tail -5 "$D/out" | sed 's/^/     /'
    fi
}

# A new login terminal of the stranger: nothing from the caller's environment.
TERMINAL=(env -i HOME="$H" PATH=/usr/bin:/bin SHELL=/bin/bash bash -lc)
terminal() { "${TERMINAL[@]}" "cd '$D/work' && $1"; }

bootstrap() {
    env -i HOME="$H" PATH="$1" SHELL=/bin/bash /bin/sh -s -- "file://$D/pub" < "$ROOT/tools/release/install.sh"
}

serves_greeting() {
    local port
    port=$(python3 -Ic 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    # not through `terminal`: $! must be the server itself, or killing it leaves the server running
    "${TERMINAL[@]}" "cd '$D/work/api' && exec ./api $port" > "$D/server.log" 2>&1 &
    SERVER_PID=$!
    curl -sf --retry 50 --retry-delay 1 --retry-connrefused "http://127.0.0.1:$port/hello/firn" | grep -x 'hello firn' >/dev/null
    local rc=$?
    kill $SERVER_PID && wait $SERVER_PID
    SERVER_PID=
    return $rc
}

install_line_in_docs() {
    grep -F 'curl -fsSL https://playground.fleitec.com/firn/install.sh | sh' "$ROOT/$1" >/dev/null &&
        grep -F 'irm https://playground.fleitec.com/firn/install.ps1 | iex' "$ROOT/$1" >/dev/null
}

missing_linker() {
    ! bootstrap "$D/nold" > "$D/nold.log" 2>&1 &&
        grep "linker 'ld' is missing" "$D/nold.log" >/dev/null && [ ! -e "$H/.firn" ]
}

mkdir -p "$H" "$D/work"
check "README shows the install commands" install_line_in_docs README.md
check "package HEAD" bash tools/release/publish.sh --out "$D/pub" --version 0.1.1 --firnc "$FIRNC"
START=$(date +%s)
check "install with the README command" bootstrap /usr/bin:/bin
check "new terminal finds firn" terminal "firn version && firnc --help >/dev/null"
check "console: new, run, test" terminal "firn new hello && cd hello && firn run && firn test"
check "web-api: new, test, build" terminal "firn new web-api api && cd api && firn test && firn build . -o api"
check "web-api: answers a request" serves_greeting
check "desktop-app: new, test, build" terminal "firn new desktop-app win && cd win && firn test && firn build . -o win"
check "desktop-app: opens its window" python3 -I "$ROOT/tools/release/window_check.py" "$ROOT/tools" "$D/work/win/win" win
ELAPSED=$(($(date +%s) - START))
check "running apps after ${ELAPSED}s (limit ${BUDGET_S}s)" test "$ELAPSED" -le "$BUDGET_S"
check "uninstall takes the PATH line back" terminal "firn uninstall --yes && ! grep -r '$BIN' '$H/.profile'"

# A fresh system without binutils: every tool of the installer, but no ld.
mkdir -p "$D/nold"
for tool in cat cp curl dirname env grep gzip ln mkdir mktemp mv readlink rm sed sh sha256sum tar uname; do
    ln -s "$(command -v $tool)" "$D/nold/$tool"
done
rm -rf "$H"; mkdir -p "$H"
check "a missing linker stops the installer before the download, with the fix" missing_linker
echo "newcomer: $PASS ok, $FAIL errors"
[ "$FAIL" -eq 0 ]
