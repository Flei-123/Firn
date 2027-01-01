#!/usr/bin/env bash
# tools/mc/play/vanref_dim_shot.sh <out_dir> <mcplay_binary> -- the same Nether and End view in real vanilla 1.20.1 and in
# mcplay (OpenGL), to <out_dir>/{van,mc}_{nether,end}.png. For judging light and sky by eye; needs $VANREF (see vanref_shot.sh).
set -uo pipefail
cd "$(dirname "$0")/../../.."
OUT=$1; BIN=$2
REF=${VANREF:-/root/.w5/vanref}
W=$(mktemp -d); mkdir -p "$OUT"
PIDS=""
cleanup() { for p in $PIDS; do kill "$p" 2>/dev/null; done; sleep 2; for p in $PIDS; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
PORT=$(free_port); RPORT=$(free_port)
cp -r "$REF/srv" "$W/srv"
sed -i "s/^server-port=.*/server-port=$PORT/;s/^rcon.port=.*/rcon.port=$RPORT/;s/^query.port=.*/query.port=$PORT/" "$W/srv/server.properties"
( cd "$W/srv" && exec java -Xmx1G -jar server.jar nogui >"$W/server.log" 2>&1 ) & PIDS="$PIDS $!"
for _ in $(seq 180); do grep -q "Done (" "$W/server.log" 2>/dev/null && break; sleep 1; done
grep -q "Done (" "$W/server.log" || { echo "server did not start"; exit 1; }
rcon() { local c; for c in "$@"; do python3 -I "$REF/tools/rcon.py" "$RPORT" hb "$c" >/dev/null 2>&1; done; }

# a small room open to the front: lit by the dimension's ambient light only
scene() {
    local dim=$1 floor=$2 y=$3
    rcon "gamemode creative HB" "execute in $dim run tp HB 0.5 $y 0.5 0 0"
    sleep 6
    rcon "execute in $dim run fill -8 $((y - 1)) -6 8 $((y + 12)) 16 air" "execute in $dim run fill -8 $((y - 1)) -6 8 $((y - 1)) 16 $floor" \
         "execute in $dim run fill -4 $y 9 -2 $((y + 3)) 9 $floor" "execute in $dim run fill 2 $y 7 4 $((y + 2)) 7 stone" \
         "execute in $dim run setblock 0 $y 8 white_concrete" "execute in $dim run kill @e[type=!player]" "execute in $dim run tp HB 0.5 $y 0.5 0 -12"
    sleep 8
}
shot() {
    DISPLAY=:$1 xwd -root -silent -out "$W/t.xwd" && python3 -I tools/mc/menu/xwd_to_ppm.py "$W/t.xwd" "$W/t.ppm" &&
        python3 -I -c 'import sys;from PIL import Image;Image.open(sys.argv[1]).save(sys.argv[2])' "$W/t.ppm" "$2"
}
joins() { grep -c "joined the game" "$W/srv/logs/latest.log" 2>/dev/null || true; }
wait_joins() { for _ in $(seq 180); do [ "$(joins)" -ge "$1" ] && return 0; sleep 1; done; return 1; }
both_scenes() {
    local display=$1 tag=$2
    scene minecraft:the_nether netherrack 100
    DISPLAY=:$display xdotool key F1; sleep 2
    shot "$display" "$OUT/${tag}_nether.png"
    scene minecraft:the_end end_stone 100
    shot "$display" "$OUT/${tag}_end.png"
}

DV=$(bash tools/mc/pick_display.sh 140 30); DV=${DV#:}
Xvfb :"$DV" -screen 0 854x480x24 >/dev/null 2>&1 & PIDS="$PIDS $!"
bash tools/mc/wait_display.sh "$DV"
NAT="$W/nat"; mkdir -p "$NAT" "$W/gd"
for j in $(cd "$REF" && find libs -name "*natives-linux.jar"); do (cd "$NAT" && unzip -qo "$REF/$j" 2>/dev/null); done
printf '%s\n' gamma:0.5 fov:0.0 renderDistance:6 onboardAccessibility:false > "$W/gd/options.txt"
( cd "$REF" && DISPLAY=:$DV exec java -Xmx1G -Djava.library.path="$NAT" -Dorg.lwjgl.librarypath="$NAT" -cp "$(cat cp.txt):/root/.w5/jars/client-1.20.1.jar" \
    net.minecraft.client.main.Main --username HB --version 1.20.1 --gameDir "$W/gd" --assetsDir "$REF/assets" --assetIndex 5 --accessToken 0 \
    --uuid 0123456789abcdef0123456789abcdef --userType legacy --width 854 --height 480 --quickPlayMultiplayer 127.0.0.1:"$PORT" >"$W/van.log" 2>&1 ) & VP=$!
PIDS="$PIDS $VP"
wait_joins 1 || { tail -5 "$W/van.log"; echo "vanilla client did not join"; exit 1; }
sleep 10
both_scenes "$DV" van
kill "$VP"; sleep 3; rcon "kick HB"; sleep 2

DM=$(bash tools/mc/pick_display.sh 171 30); DM=${DM#:}
Xvfb :"$DM" -screen 0 854x480x24 >/dev/null 2>&1 & PIDS="$PIDS $!"
bash tools/mc/wait_display.sh "$DM"
DISPLAY=:$DM MCPLAY_GL=1 MCPLAY_W=854 MCPLAY_H=480 MCPLAY_VIEW=6 MCPLAY_AUDIO=0 MCPLAY_CONFIG="$W" MC_VANILLA_JAR=/root/.w5/jars/client-1.20.1.jar \
    MC_VANILLA_CACHE="$W/cache" "$BIN" 127.0.0.1 "$PORT" HB >"$W/mc.log" 2>&1 & PIDS="$PIDS $!"
wait_joins 2 || { tail -5 "$W/mc.log"; echo "mcplay did not join"; exit 1; }
sleep 10
both_scenes "$DM" mc
grep -E "gl renderer|dimension" "$W/mc.log"
echo DONE
