#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
. "$ROOT/tools/testkit/firnc.sh"
export TOOL_FIRNC=$FIRNC
# The installed driver reads FIRNC as "use this compiler": a caller's export must not reach it.
export -n FIRNC
D=$(mktemp -d)
SERVER_PID=
CHANNELS_PID=
cleanup() { kill $SERVER_PID $CHANNELS_PID 2>/dev/null; rm -rf "$D"; }
trap cleanup EXIT
PUB=$D/pub
export FIRN_HOME=$D/home
unset FIRNLIB FIRN_TOOLCHAIN
PASS=0
FAIL=0
ok() { PASS=$((PASS + 1)); echo "ok   $1"; }
bad() { FAIL=$((FAIL + 1)); echo "FAIL $1"; }
expect() { local what=$1; shift; if "$@" >"$D/out" 2>&1; then ok "$what"; else bad "$what"; sed 's/^/     /' "$D/out" | head -5; fi; }
expect_fail() { local what=$1; shift; if "$@" >"$D/out" 2>&1; then bad "$what (succeeded)"; else ok "$what"; fi; }
# A loaded machine needs longer than a fixed sleep until a server listens: ask, up to 60 s, while it lives.
wait_listening() {
    local pid=$1 port=$2 end=$((SECONDS + 60))
    until (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; do
        kill -0 "$pid" 2>/dev/null && [ $SECONDS -lt $end ] || { bad "server on port $port listens"; return 1; }
        sleep 0.1
    done
}
has() { grep -q -- "$2" "$D/out" && ok "$1" || { bad "$1"; sed 's/^/     /' "$D/out" | head -5; }; }
# The smallest library a published toolchain compiles with; std.env and std.process import lib/plat.
LIBS="std rt rc plat"
publish() { bash tools/release/publish.sh --out "$PUB" --channel stable --gate-stamp "$D/stamp" --firnc "${2:-$FIRNC}" --lib-dirs "$LIBS" --version "$1" ${3:-} >"$D/pub.log" 2>&1 || { cat "$D/pub.log"; return 1; }; }
current() { readlink "$FIRN_HOME/current" | sed 's#.*/##'; }
printf 'commit=%s\nresult=green\n' "$(git rev-parse HEAD)" > "$D/stamp"
F=$FIRN_HOME/bin/firn
FC=$FIRN_HOME/bin/firnc

expect "tcbrand.fi matches brand.toml" bash tools/brand.sh --check-fi
# No PowerShell here: keep the one line that stops install.ps1 from gluing two PATH entries together.
expect "installer keeps the user PATH a list" grep -qF '$entries = @(' tools/release/windows/install.ps1
expect "publish 0.1.1" publish 0.1.1
expect_fail "stable without green stamp is refused" bash tools/release/publish.sh --out "$PUB" --channel stable --firnc "$FIRNC" --lib-dirs std --version 0.1.9
# gate.sh refuses a dirty tree, so this part needs a clean one.
if [ -z "$(git status --porcelain --untracked-files=no)" ]; then
    expect_fail "a shortened gate run is not green" bash tools/release/gate.sh --stages '' --no-fixpoint --out "$D/partial"
    expect "its stamp says partial" grep -qx result=partial "$D/partial"
else
    echo "skip shortened gate run (working tree not clean)"
fi
expect_fail "publishing an older version is refused" publish 0.1.0
expect "manifest is valid JSON with sha256" python3 -I -c "import json,sys; m=json.load(open('$PUB/stable/manifest.json')); assert len(m['platforms']['linux-x86_64']['sha256'])==64"
expect "bootstrap install.sh (file://)" sh tools/release/install.sh "file://$PUB" stable
[ "$(current)" = 0.1.1 ] && ok "current -> 0.1.1" || bad "current -> 0.1.1 ($(current))"
expect "firn version" "$F" version; has "version names 0.1.1" "firn 0.1.1"
printf 'import std.io\nfn main() -> i32 {\n    io.print_line("hello-through-shim")\n    return 0\n}\n' > "$D/h.fi"
expect "firnc shim compiles" "$FC" "$D/h.fi" -o "$D/h"
expect "compiled program runs" "$D/h"; has "program output" hello-through-shim
expect "firn run" "$F" run "$D/h.fi"; has "firn run output" hello-through-shim
expect "firn build" "$F" build "$D/h.fi" -o "$D/h2"
expect "firn doctor" env PATH="$FIRN_HOME/bin:$PATH" "$F" doctor

# Project commands of the installed driver (the same ones on Linux and Windows).
in_dir() { (cd "$1" && shift && "$@"); }
expect "firn new" in_dir "$D" "$F" new app
expect "firn run DIR" "$F" run "$D/app"; has "template program output" '^hi$'
expect "firn test DIR" "$F" test "$D/app"; has "template test passes" "passed 1, failed 0"
expect "firn check DIR" "$F" check "$D/app"
expect "firn eval" "$F" eval '6*7'; has "eval prints the value" '^42$'
expect "firn new --lib" in_dir "$D" "$F" new geo --lib
expect "firn add path dependency" in_dir "$D/app" "$F" add geo ../geo
expect "firn run with dependency" "$F" run "$D/app"

expect "publish 0.1.2" publish 0.1.2
expect "firn upgrade -> 0.1.2" "$F" upgrade; has "upgrade message" "now using firn 0.1.2"
has "upgrade shows the change" "0.1.1 → 0.1.2"
has "upgrade shows what is new" "What's new: "
[ "$(current)" = 0.1.2 ] && ok "current -> 0.1.2" || bad "current -> 0.1.2"
expect "firn list" "$F" list; has "list shows old version" "  0.1.1"; has "list marks current" "\* 0.1.2"
expect "upgrade again is a no-op" "$F" upgrade; has "up to date" "is up to date"

mkdir -p "$D/proj/src"
echo "firn 0.1.1" > "$D/proj/firn.toolchain"
expect "project pin picks 0.1.1" bash -c "cd '$D/proj/src' && '$F' version"; has "pinned project version" "firn 0.1.1"
expect "firnc shim inside pinned project" bash -c "cd '$D/proj/src' && '$FC' '$D/h.fi' -o '$D/h3' && '$D/h3'"
echo "firn >=0.1.2" > "$D/proj2.toolchain"; mkdir -p "$D/proj2"; mv "$D/proj2.toolchain" "$D/proj2/firn.toolchain"
expect "range wish uses current" bash -c "cd '$D/proj2' && '$F' version"; has "range version" "firn 0.1.2"
echo "firn 0.9.0" > "$D/proj2/firn.toolchain"
expect_fail "missing pinned version is an error" bash -c "cd '$D/proj2' && '$F' version"
echo "firn 0.1.2" > "$D/proj2/firn.toolchain"
expect "upgrade reports stale project pins" "$F" upgrade; has "stale project listed" "proj/firn.toolchain (firn 0.1.1)"

expect "publish 0.1.3" publish 0.1.3
cp "$PUB/stable/manifest.json" "$D/good.json"
python3 -I - "$PUB/stable/manifest.json" "$PUB/stable/manifest-0.1.3.json" <<'PY'
import json, sys
for p in sys.argv[1:]:
    t = open(p).read()
    h = json.loads(t)["platforms"]["linux-x86_64"]["sha256"]
    open(p, "w").write(t.replace(h, ("0" if h[0] != "0" else "1") + h[1:]))
PY

expect_fail "upgrade with a wrong hash fails" "$F" upgrade; has "hash error named" "SHA-256 mismatch"
[ "$(current)" = 0.1.2 ] && ok "current stays 0.1.2 after bad hash" || bad "current stays 0.1.2 after bad hash"
[ ! -e "$FIRN_HOME/versions/0.1.3" ] && [ -z "$(ls -A "$FIRN_HOME/versions" | grep stage)" ] && ok "nothing left of the bad download" || bad "nothing left of the bad download"
cp "$D/good.json" "$PUB/stable/manifest.json"
cp "$D/good.json" "$PUB/stable/manifest-0.1.3.json"

printf '#!/bin/sh\necho broken >&2\nexit 3\n' > "$D/broken-firnc"; chmod +x "$D/broken-firnc"
expect "publish broken 0.1.4" publish 0.1.4 "$D/broken-firnc"
expect_fail "upgrade to a broken compiler fails the selftest" "$F" upgrade; has "selftest named" "selftest"
[ "$(current)" = 0.1.2 ] && ok "current stays 0.1.2 after failed selftest" || bad "current stays 0.1.2 after failed selftest"
expect "publish 0.1.5" publish 0.1.5

expect "pin 0.1.3" "$F" upgrade --pin 0.1.3; [ "$(current)" = 0.1.3 ] && ok "current -> 0.1.3 (pinned)" || bad "current -> 0.1.3 (pinned)"
expect "pinned upgrade holds" "$F" upgrade; has "pin message" "pinned to 0.1.3"
expect "unpin upgrades" "$F" upgrade --unpin; [ "$(current)" = 0.1.5 ] && ok "current -> 0.1.5 after unpin" || bad "current -> 0.1.5 after unpin"
expect "firn use 0.1.1" "$F" use 0.1.1; [ "$(current)" = 0.1.1 ] && ok "use switches" || bad "use switches"
expect "firn use 0.1.5" "$F" use 0.1.5

expect "publish 0.1.6 with floor 0.1.6" publish 0.1.6 "$FIRNC" "--min-version 0.1.6"
expect "update (alias) -> 0.1.6 raises the floor" "$F" update; has "update shows the change" "0.1.5 → 0.1.6"
expect "update when current is a no-op" "$F" update; has "update up to date" "is up to date"
expect "help names update" "$F" help; has "usage lists update" "upgrade | update"
grep -qx 'floor=0.1.6' "$FIRN_HOME/config" && ok "floor stored" || bad "floor stored"
cp "$PUB/stable/manifest-0.1.2.json" "$PUB/stable/manifest.json"
expect_fail "replayed old manifest below floor refused" "$F" install; has "floor refusal" "older than the trusted floor"

if [ -n "${WIN_FIRNC:-}" ]; then
    expect "publish 0.1.7 with a windows archive" bash tools/release/publish.sh --out "$PUB" --channel stable --gate-stamp "$D/stamp" --firnc "$FIRNC" --lib-dirs "$LIBS" --version 0.1.7 --firnc-for windows-x86_64="$WIN_FIRNC" --extras-cache "$D/extras"
    expect "windows archive carries the tool, compiler and installer, no GNU tools" python3 -I - "$PUB/stable/firn-0.1.7-windows-x86_64.zip" <<'PY'
import sys, zipfile
names = zipfile.ZipFile(sys.argv[1]).namelist()
top = "firn-0.1.7-windows-x86_64/"
for need in ("bin/firn.exe", "bin/firnc.exe", "bin/firnfmt.exe", "templates/console/firn.package", "install.ps1", "INSTALL.cmd", "VERSION", "PLATFORM"):
    assert top + need in names, need
assert any(n.startswith(top + "lib/std/") for n in names)
assert any(n.endswith(".vsix") for n in names)
# firnc writes executables, DLLs and objects itself.
assert not any(n.endswith(("as.exe", "ld.exe")) for n in names)
# The project commands are firn.exe: a script next to it would shadow it in PowerShell.
assert not any(n.endswith((".ps1", ".cmd")) and n.startswith(top + "bin/") for n in names)
PY
    python3 -I -c "import json; m=json.load(open('$PUB/stable/manifest.json')); assert 'windows-x86_64' in m['platforms'] and len(m['platforms']['windows-x86_64']['sha256'])==64" && ok "manifest lists windows-x86_64" || bad "manifest lists windows-x86_64"
    cp "$PUB/stable/manifest-0.1.6.json" "$PUB/stable/manifest.json"
fi

PORT=$(python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
python3 -I -m http.server "$PORT" --bind 127.0.0.1 --directory "$PUB" >/dev/null 2>&1 &
SERVER_PID=$!
cp "$PUB/stable/manifest-0.1.6.json" "$PUB/stable/manifest.json"
wait_listening $SERVER_PID "$PORT"
export FIRN_HOME=$D/home2
expect "bootstrap over http://127.0.0.1" sh tools/release/install.sh "http://127.0.0.1:$PORT" stable
expect "http install runs" "$FIRN_HOME/bin/firn" version; has "http version" "firn 0.1.6"

CHANNELS_PORT=$(python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
FIRN_CHANNELS_DIR=$PUB FIRN_CHANNELS_HOST=127.0.0.1 FIRN_CHANNELS_PORT=$CHANNELS_PORT python3 -I tools/release/channels/server.py >"$D/channels.log" 2>&1 &
CHANNELS_PID=$!
wait_listening $CHANNELS_PID "$CHANNELS_PORT"
code_of() { curl -s -o /dev/null -w '%{http_code}' "$1"; }
[ "$(code_of "http://127.0.0.1:$CHANNELS_PORT/stable/manifest.json")" = 200 ] && ok "channel server serves the manifest" || bad "channel server serves the manifest"
[ "$(code_of "http://127.0.0.1:$CHANNELS_PORT/stable/firn-0.1.6-linux-x86_64.tar.gz")" = 200 ] && ok "channel server serves an archive" || bad "channel server serves an archive"
[ "$(code_of "http://127.0.0.1:$CHANNELS_PORT/stable/")" = 404 ] && ok "channel server has no listing" || bad "channel server has no listing"
[ "$(code_of "http://127.0.0.1:$CHANNELS_PORT/stable/../../etc/passwd")" = 404 ] && ok "channel server refuses traversal" || bad "channel server refuses traversal"
export FIRN_HOME=$D/home3
expect "bootstrap through the channel server" sh tools/release/install.sh "http://127.0.0.1:$CHANNELS_PORT" stable
has "channel install names the version" "firn installed"

expect_fail "uninstall without --yes only asks" "$FIRN_HOME/bin/firn" uninstall
expect "firn uninstall --yes" "$FIRN_HOME/bin/firn" uninstall --yes
[ ! -e "$FIRN_HOME/versions" ] && [ ! -e "$FIRN_HOME/bin/firn" ] && ok "uninstall removed versions and shims" || bad "uninstall removed versions and shims"

echo "toolchain e2e: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
