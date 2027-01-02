#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# The download of the Minecraft files (lib/mc/assetfetch) against a local miniature mirror: layout, digests, resume,
# and the negative control "a changed object is refused". No network, no Mojang files.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
. "$ROOT/tools/testkit/firnc.sh"
D=$(mktemp -d)
PID=""
trap '[ -z "$PID" ] || kill "$PID" 2>/dev/null || true; rm -rf "$D"' EXIT
fail() { echo "FAIL assetfetch: $1"; exit 1; }

FIRNLIB="$ROOT/lib" "$FIRNC" "$ROOT/tools/mc/play/assetfetch_probe.fi" -o "$D/probe"
PORT=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
BASE=http://127.0.0.1:$PORT
python3 -I "$ROOT/tools/mc/play/assetfetch_mirror.py" "$D/mirror" "$BASE"
python3 -I -m http.server "$PORT" --bind 127.0.0.1 --directory "$D/mirror" >"$D/http.log" 2>&1 &
PID=$!
for _ in $(seq 100); do curl -sf "$BASE/manifest.json" >/dev/null && break; sleep 0.1; done

run() { MCPLAY_FETCH_MANIFEST=$BASE/manifest.json MCPLAY_FETCH_OBJECTS=$BASE/objects "$D/probe" "$1"; }

run "$D/home" >"$D/out" || fail "first fetch"
cmp "$D/mirror/client.jar" "$D/home/versions/1.20.1/1.20.1.jar" || fail "client jar differs"
[ -f "$D/home/versions/1.20.1/fetch.done" ] || fail "no completion marker"
[ -f "$D/home/assets/indexes/5.json" ] || fail "no asset index"
[ "$(find "$D/home/assets/objects" -type f | wc -l)" = 4 ] || fail "expected the two sounds, the two font files and no music"

: >"$D/http.log"
run "$D/home" >"$D/out" || fail "second fetch"
if grep -q 'GET /client.jar\|GET /objects/' "$D/http.log"; then fail "files that are already right were fetched again"; fi

# one of the files the client fetches: the mirror also holds music it leaves alone
victim=$D/mirror/objects/$(cd "$D/home/assets/objects" && find . -type f | head -1)
echo tampered >"$victim"
if run "$D/bad" >"$D/out"; then fail "a changed object was accepted"; fi
grep -q '^FAIL fetch' "$D/out" || fail "negative control ended without the FAIL line"
[ ! -f "$D/bad/versions/1.20.1/fetch.done" ] || fail "marker written for a failed fetch"
echo "OK assetfetch"
