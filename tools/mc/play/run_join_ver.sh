#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/play/run_join_ver.sh <version> <protocol> -- mcplay joins a real vanilla server of that version (Xvfb, CPU raster),
# needs chunks > 0, frames > 0, a non-trivial picture. Prints `RESULT mc-play-join <version>: ok`.
# Env: PLACE_WALLS=a,b,c,d (blocks placed as four walls around the player 6 s after the join), JAR (server jar), JAVA, FIRNC, MC_VIEW (4), MCPLAY_PNG_OUT (screenshot copy), MCPLAY_GFX (default cpu raster), RUN_S (12).
set -uo pipefail
cd "$(dirname "$0")/../../.."
VER=${1:?version}
PROTO=${2:?protocol}
FIRNC=${FIRNC:-compiler/target/release/firnc}
[ -x "$FIRNC" ] || FIRNC=/root/firn/compiler/target/release/firnc
export FIRNLIB="$(pwd)/lib"
JAR=${JAR:-/root/.w5/jars/server-$VER.jar}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}
VIEW=${MC_VIEW:-4}
W=$(mktemp -d); SRV_PID=""; XV_PID=""
cleanup() { exec 3>&- 2>/dev/null; [ -n "$XV_PID" ] && kill "$XV_PID" 2>/dev/null; [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null && sleep 1 && kill -9 "$SRV_PID" 2>/dev/null; rm -rf "$W"; }
trap cleanup EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-play-join $VER: FAIL"; exit 1; }
for t in Xvfb python3; do command -v $t >/dev/null || fail "missing tool: $t"; done
[ -f "$JAR" ] || fail "missing server jar $JAR"
$FIRNC --opt-level=dev-fast -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
listed=$("$W/mcplay" --list-versions 2>/dev/null)
python3 -I -c 'import json,sys; d=json.loads(sys.argv[1])["versions"]; assert any(e["name"]==sys.argv[2] and e["client"] for e in d)' "$listed" "$VER" 2>/dev/null || fail "mcplay --list-versions does not list $VER"
mkdir -p "$W/srv"
cp "$JAR" "$W/srv/server.jar"
echo "eula=true" > "$W/srv/eula.txt"
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
cat > "$W/srv/server.properties" <<PROPS
server-ip=127.0.0.1
server-port=$PORT
online-mode=false
gamemode=creative
force-gamemode=true
level-seed=4242
view-distance=$VIEW
simulation-distance=$VIEW
spawn-protection=0
difficulty=peaceful
spawn-monsters=false
spawn-animals=false
spawn-npcs=false
enable-rcon=false
enable-query=false
white-list=false
enforce-whitelist=false
max-players=4
PROPS
mkfifo "$W/in"; exec 3<>"$W/in"
( cd "$W/srv" && exec "$JAVA" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
SRV_PID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || { tail -10 "$W/server.log"; fail "server did not start"; }
echo "time set day" >&3
DN=$(bash tools/mc/pick_display.sh 90 100)
Xvfb :$DN -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
bash tools/mc/wait_display.sh $DN
export DISPLAY=:$DN
cat > "$W/pix.py" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
print(len(set(im.crop((0, 60, 640, 360)).getdata())))
PY
if [ -n "${PLACE_WALLS:-}" ]; then
    IFS=',' read -r -a WALLS <<< "$PLACE_WALLS"
    ( sleep "${PLACE_DELAY_S:-6}"
      echo "execute at Player run fill ~5 ~-1 ~-5 ~5 ~4 ~5 minecraft:${WALLS[0]}" >&3
      echo "execute at Player run fill ~-5 ~-1 ~-5 ~-5 ~4 ~5 minecraft:${WALLS[1]:-${WALLS[0]}}" >&3
      echo "execute at Player run fill ~-5 ~-1 ~5 ~5 ~4 ~5 minecraft:${WALLS[2]:-${WALLS[0]}}" >&3
      echo "execute at Player run fill ~-5 ~-1 ~-5 ~5 ~4 ~-5 minecraft:${WALLS[3]:-${WALLS[0]}}" >&3 ) &
fi
env MCPLAY_PROTOCOL=$PROTO MCPLAY_GL=0 MCPLAY_VSYNC=0 MCPLAY_AUDIO=0 MCPLAY_RUN_S=${RUN_S:-12} MCPLAY_VIEW=$VIEW MCPLAY_FPS=30 MCPLAY_W=640 MCPLAY_H=360 MCPLAY_SHOT="$W/shot.png" \
    timeout 240 "$W/mcplay" 127.0.0.1 "$PORT" Player > "$W/play.out" 2>&1
rc=$?
tail -8 "$W/play.out" | sed 's/^/  /'
grep -E "lost connection|Disconnect|Kick|rror|xception" "$W/server.log" | tail -4 | cut -c1-300 | sed 's/^/  srv: /'
ERR=0
[ $rc -eq 0 ] || { echo "  FAIL  mcplay exit code $rc"; ERR=1; }
grep -q "Player joined the game" "$W/server.log" || { echo "  FAIL  server never saw the join"; ERR=1; }
FR=$(grep -o 'frames=[0-9]*' "$W/play.out" | head -1 | cut -d= -f2); CH=$(grep -o 'chunks=[0-9]*' "$W/play.out" | head -1 | cut -d= -f2)
[ "${FR:-0}" -gt 20 ] || { echo "  FAIL  too few frames (${FR:-0})"; ERR=1; }
[ "${CH:-0}" -gt 10 ] || { echo "  FAIL  too few chunks (${CH:-0})"; ERR=1; }
COLORS=$(python3 -I "$W/pix.py" "$W/shot.png" 2>/dev/null | tail -1)
[ "${COLORS:-0}" -ge 40 ] || { echo "  FAIL  picture has too few colors (${COLORS:-0})"; ERR=1; }
[ -n "${MCPLAY_PNG_OUT:-}" ] && cp "$W/shot.png" "$MCPLAY_PNG_OUT" 2>/dev/null
echo "  info  frames=${FR:-0} chunks=${CH:-0} colors=${COLORS:-0}"
if [ $ERR -eq 0 ]; then echo "RESULT mc-play-join $VER: ok"; else echo "RESULT mc-play-join $VER: FAIL"; exit 1; fi
