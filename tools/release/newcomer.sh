#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# The stranger's path: install with the README command into an empty HOME, reach a running console
# program, web API and fUi window within 5 minutes. publish.sh packages HEAD, not the work tree.
# Usage: newcomer.sh [--windows] [--live]
#   --windows  also run the path on a free Windows PC (without --live: WIN_FIRNC=firnc.exe of HEAD)
#   --live     install from the published channel instead of a package of HEAD
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
NEWCOMER=$ROOT/tools/release/newcomer
WINDOWS=0
LIVE=0
for arg in "$@"; do
    case $arg in
        --windows) WINDOWS=1 ;;
        --live) LIVE=1 ;;
        *) echo "usage: newcomer.sh [--windows] [--live]" >&2; exit 2 ;;
    esac
done
PACKAGE_ARGS=()
if [ $LIVE = 0 ]; then
    . "$ROOT/tools/testkit/firnc.sh"
    if [ $WINDOWS = 1 ]; then
        [ -f "${WIN_FIRNC:-}" ] || { echo "--windows needs WIN_FIRNC=/path/to/firnc.exe" >&2; exit 2; }
        PACKAGE_ARGS=(--firnc-for "windows-x86_64=$WIN_FIRNC")
    fi
fi
BUDGET_S=300
NO_FREE_MACHINE=75
D=$(mktemp -d)
# A fixed folder: heavy keeps one workspace per folder on the other PC.
STAGE=$ROOT/.newcomer-windows
SERVER_PID=
trap 'kill $SERVER_PID 2>/dev/null; rm -rf "$D" "$STAGE"' EXIT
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

readme_line() { grep -m1 -E "$1" "$ROOT/README.md"; }
LINUX_INSTALL=$(readme_line '^curl -fsSL https://.*/install\.sh \| sh$')
WINDOWS_INSTALL=$(readme_line '^irm https://.*/install\.ps1 \| iex$')

# A new login terminal of the stranger: nothing from the caller's environment.
TERMINAL=(env -i HOME="$H" PATH=/usr/bin:/bin SHELL=/bin/bash bash -lc)
terminal() { "${TERMINAL[@]}" "cd '$D/work' && $1"; }

bootstrap() {
    local stranger=(env -i HOME="$H" PATH="$1" SHELL=/bin/bash /bin/sh)
    if [ $LIVE = 1 ]; then
        "${stranger[@]}" -c "$LINUX_INSTALL"
    else
        "${stranger[@]}" -s -- "file://$D/pub" < "$ROOT/tools/release/install.sh"
    fi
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

missing_linker() {
    ! bootstrap "$D/nold" > "$D/nold.log" 2>&1 &&
        grep "linker 'ld' is missing" "$D/nold.log" >/dev/null && [ ! -e "$H/.firn" ]
}

run_steps() {
    local name folder command
    # fd 3: a step that reads stdin must not swallow the remaining steps
    while IFS=$'\t' read -r -u 3 name folder command; do
        check "$name" terminal "cd $folder && ${command//\{exe\}/}"
    done 3< "$NEWCOMER/steps.tsv"
}

linux_path() {
    local start elapsed
    start=$(date +%s)
    check "install with the README command" bootstrap /usr/bin:/bin
    run_steps
    check "web-api: answers a request" serves_greeting
    check "desktop-app: opens its window" python3 -I "$NEWCOMER/window_check.py" "$ROOT/tools" "$D/work/win/win" win
    elapsed=$(($(date +%s) - start))
    check "running apps after ${elapsed}s (limit ${BUDGET_S}s)" test "$elapsed" -le "$BUDGET_S"
    check "uninstall takes the PATH line back" terminal "firn uninstall --yes && ! grep -r '$BIN' '$H/.profile'"

    # A fresh system without binutils: every tool of the installer, but no ld.
    mkdir -p "$D/nold"
    for tool in cat cp curl dirname env grep gzip ln mkdir mktemp mv readlink rm sed sh sha256sum tar uname; do
        ln -s "$(command -v $tool)" "$D/nold/$tool"
    done
    rm -rf "$H"; mkdir -p "$H"
    check "a missing linker stops the installer before the download, with the fix" missing_linker
}

windows_path() {
    rm -rf "$STAGE" && mkdir -p "$STAGE"
    cp "$NEWCOMER"/{windows.ps1,user_environment.ps1,steps.tsv} "$STAGE/"
    local payload=pub
    if [ $LIVE = 1 ]; then
        payload=install-line.txt
        echo "$WINDOWS_INSTALL" > "$STAGE/$payload"
    else
        cp -r "$D/pub" "$STAGE/pub"
    fi
    (cd "$STAGE" && HEAVY_WAIT=${NEWCOMER_WINDOWS_WAIT:-1800} /root/jarvis/bin/heavy --anywhere \
        --send windows.ps1 --send user_environment.ps1 --send steps.tsv --send "$payload" \
        --windows 'powershell -NoProfile -ExecutionPolicy Bypass -File windows.ps1')
}

mkdir -p "$H" "$D/work"
check "README shows the install commands" test -n "$LINUX_INSTALL" -a -n "$WINDOWS_INSTALL"
[ $LIVE = 1 ] || check "package HEAD" bash tools/release/publish.sh --out "$D/pub" --version 0.1.1 --firnc "$FIRNC" "${PACKAGE_ARGS[@]}"
linux_path
echo "newcomer linux: $PASS ok, $FAIL errors"
[ $WINDOWS = 1 ] || exit $((FAIL > 0))
windows_path
windows_rc=$?
# A busy PC is no defect of the release; say so loudly instead of counting it as passed.
[ $windows_rc = $NO_FREE_MACHINE ] && { echo "newcomer windows: SKIPPED, no free Windows machine"; windows_rc=0; }
exit $((FAIL > 0 || windows_rc != 0))
