#!/usr/bin/env bash
# tools/mc/server/serverjar_run.sh -- firnmc-server gets the server jar itself: only with eula=true, sha1 checked, reused on the
# next start, and crafting with it equals vanilla 1.20.1. The "Mojang" side is a local mirror that serves the jar of MC_JARS.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JAR=${MC_JARS:-/root/.w5/jars}/server-1.20.1.jar
D=$(mktemp -d)
HTTP=""; SRV=""
trap 'kill $HTTP $SRV 2>/dev/null; rm -rf "$D"' EXIT
ERR=0
ok() { echo "  ok    $1"; }
bad() { echo "  FAIL  $1"; ERR=1; }
check() { local what=$1; shift; if "$@"; then ok "$what"; else bad "$what"; fi; }
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }

[ -f "$JAR" ] || { echo "  FAIL  no $JAR"; exit 1; }
$FIRNC -o "$D/server" demos/firnmc-server/main.fi 2>"$D/err" || { echo "  FAIL  compile firnmc-server"; head -5 "$D/err"; exit 1; }
MPORT=$(free_port); BASE=http://127.0.0.1:$MPORT
python3 -I tools/mc/play/assetfetch_mirror.py "$D/mirror" "$BASE" "$JAR"
python3 -I -m http.server "$MPORT" --bind 127.0.0.1 --directory "$D/mirror" >"$D/http.log" 2>&1 &
HTTP=$!
for _ in $(seq 100); do curl -sf "$BASE/manifest.json" >/dev/null && break; sleep 0.1; done
export MCPLAY_FETCH_MANIFEST=$BASE/manifest.json

# start_once <server dir>: one start until "Done (", then a clean stop. The log is <server dir>/out.
start_once() {
  mkdir -p "$1"
  [ -f "$1/server.properties" ] || printf 'server-ip=127.0.0.1\nserver-port=%s\nlevel-type=flat\ngenerate-structures=false\n' "$(free_port)" >"$1/server.properties"
  : >"$D/http.log"
  (cd "$D" && exec "$D/server" nogui --dir "$1" </dev/null >"$1/out" 2>&1) &
  SRV=$!
  for _ in $(seq 600); do grep -aq 'Done (' "$1/out" && break; kill -0 $SRV 2>/dev/null || break; sleep 0.2; done
  grep -aq 'Done (' "$1/out" || bad "server did not start: $(tail -3 "$1/out")"
  kill $SRV 2>/dev/null; wait $SRV 2>/dev/null; SRV=""
}
no_request() { ! grep -q 'GET ' "$D/http.log"; }
no_jar() { [ ! -e "$1/server.jar" ]; }
crafts() { ! grep -aq 'recipes: no recipes loaded' "$1/out"; }

start_once "$D/a"
check "without eula.txt it is written with eula=false" grep -qx 'eula=false' "$D/a/eula.txt"
check "without consent nothing is requested" no_request
check "without consent the log says how to agree" grep -aq 'set eula=true in eula.txt' "$D/a/out"
check "without a jar nothing can be crafted" grep -aq 'recipes: no recipes loaded' "$D/a/out"
start_once "$D/a"
check "eula=false: still nothing requested" no_request
check "eula=false: no jar" no_jar "$D/a"

echo 'eula=true' >"$D/a/eula.txt"
start_once "$D/a"
check "eula=true: the server jar is fetched unchanged" cmp -s "$JAR" "$D/a/server.jar"
check "the recipes load from the fetched jar" crafts "$D/a"
start_once "$D/a"
check "the next start reuses the jar without a request" no_request
check "the recipes load again" crafts "$D/a"

# Negative control: a jar that does not match the published sha1 must never appear.
printf x >>"$D/mirror/server.jar"
mkdir -p "$D/b"; echo 'eula=true' >"$D/b/eula.txt"
start_once "$D/b"
check "a changed jar is refused" no_jar "$D/b"
check "the refusal is reported" grep -aq 'Could not download the server jar' "$D/b/out"
cp "$JAR" "$D/mirror/server.jar"

echo "crafting with the fetched jar against vanilla:"
BOX_FETCH_JAR=1 BOX_PROTOCOL=763 BOX_BOT=bot_recipes.cjs BOX_ONLY=placeInInventory,placeInTable,placeInFurnace bash tools/mc/server/box_run.sh || ERR=1

if [ $ERR -eq 0 ]; then echo "RESULT mc-server-jar: ok"; else echo "RESULT mc-server-jar: FAIL"; fi
exit $ERR
