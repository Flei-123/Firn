#!/usr/bin/env bash
# tools/mc/play/run_weather.sh [mc_version=1.20.1] -- weather against an official server: `weather rain|thunder|clear` -> GAME_STATE_CHANGE (reasons 1/2/7/8) -> client rain / thunder level ramps up and decays (MCPLAY_WEATHER_LOG), rain / thunder / impact / fall sounds from MCPLAY_AUDIO_LOG, bolt geometry drawn

# Prints `RESULT mc-play-weather: ok|FAIL`. Env as run_inv.sh (FIRNC, JAVA, MC_VIEW, MCPLAY_KEEP_DIR).
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/testkit/firnc.sh
export FIRNLIB="$(pwd)/lib"
MCV=${1:-1.20.1}; VIEW=${MC_VIEW:-3}
case "$MCV" in 1.20.1) PROTO=763;; 1.21.1) PROTO=767;; 1.21.4) PROTO=769;; 1.21.5) PROTO=770;; 1.21.8) PROTO=772;; 1.21.11) PROTO=774;; 26.1) PROTO=775;; *) PROTO=${MCPLAY_PROTOCOL:-0};; esac
[ "$PROTO" != 0 ] || { echo "unknown version $MCV (set MCPLAY_PROTOCOL)"; exit 2; }
export MCPLAY_PROTOCOL=$PROTO
JAVA=${JAVA:-/usr/bin/java}; [ -x /root/tools/jdk25/bin/java ] && case "$MCV" in 1.2[1-9]*|26*) JAVA=/root/tools/jdk25/bin/java ;; esac
W=$(mktemp -d); SRV_PID=""; XV_PID=""
cleanup() { exec 3>&- 2>/dev/null; if [ -n "${MCPLAY_KEEP_DIR:-}" ]; then mkdir -p "$MCPLAY_KEEP_DIR"; cp "$W"/*.out "$W"/*.xwd "$W"/server.log "$MCPLAY_KEEP_DIR"/ 2>/dev/null; fi; [ -n "$XV_PID" ] && kill "$XV_PID" 2>/dev/null; [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null; sleep 1; rm -rf "$W"; }
trap cleanup EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-play-weather: FAIL"; exit 1; }
for t in Xvfb xdotool; do command -v $t >/dev/null || fail "missing tool: $t"; done
$FIRNC --opt-level=dev-fast -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
SND=${MCPLAY_SOUNDS:-${XDG_CACHE_HOME:-$HOME/.cache}/mcplay/sounds-$(sha256sum tools/sounds/mc.json | cut -c1-10)}
if [ ! -s "$SND/bank.json" ]; then
    $FIRNC -o "$W/sndgen" tools/sounds/gen/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "tools/sounds/gen does not compile"; }
    mkdir -p "$SND"; "$W/sndgen" tools/sounds/mc.json "$SND" >/dev/null 2>&1 || fail "sound bank generation"
fi
export MCPLAY_SOUNDS="$SND"
mkdir -p "$W/srv"
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" "$MCV" || fail "server download"
echo "eula=true" > "$W/srv/eula.txt"
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
cat > "$W/srv/server.properties" <<PROPS
server-ip=127.0.0.1
server-port=$PORT
online-mode=false
gamemode=survival
force-gamemode=true
level-seed=4242
level-type=minecraft\:flat
generate-structures=false
view-distance=$VIEW
simulation-distance=$VIEW
spawn-protection=0
difficulty=easy
spawn-monsters=false
spawn-animals=false
spawn-npcs=false
enable-rcon=false
enable-query=false
PROPS
mkfifo "$W/in"; exec 3<>"$W/in"
( cd "$W/srv" && exec "$JAVA" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
SRV_PID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || { tail -10 "$W/server.log"; fail "server did not start"; }
sleep "${RUN_INV_WARMUP:-0}" # a cold 1.21.11 / 26.1 server answers the first login late
for gr in "doDaylightCycle false" "doMobSpawning false" "doWeatherCycle false" "naturalRegeneration false"; do echo "gamerule $gr" >&3; done
echo "time set day" >&3
DN=$(bash tools/mc/pick_display.sh 120 70)
Xvfb :$DN -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
bash tools/mc/wait_display.sh $DN
export DISPLAY=:$DN
ERR=0
FIRN_AUDIO="file:$W/weather.wav" MCPLAY_CREATIVE=0 MCPLAY_AUDIO_LOG=1 MCPLAY_WEATHER_LOG=1 MCPLAY_BIOME_LOG=1 MCPLAY_RUN_S=${WEATHER_RUN_S:-150} MCPLAY_VIEW=$VIEW MCPLAY_FPS=30 MCPLAY_W=640 MCPLAY_H=360 \
    timeout 200 "$W/mcplay" 127.0.0.1 "$PORT" WeatherA > "$W/a.out" 2>&1 &
PP=$!
shot() { xwd -root -silent -out "$W/$1.xwd" 2>/dev/null; }
wait_for() { # pattern, seconds
    local i
    for i in $(seq 1 "$2"); do grep -Eq "$1" "$W/a.out" 2>/dev/null && return 0; kill -0 "$PP" 2>/dev/null || return 1; sleep 1; done
    return 1
}
for i in $(seq 1 90); do grep -q "WeatherA joined the game" "$W/server.log" 2>/dev/null && break; sleep 1; done
sleep 4
if [ "$PROTO" = 763 ]; then
    FALL_FROM=$(wc -l < "$W/a.out")
    echo "execute at WeatherA run tp WeatherA ~ ~12 ~" >&3
    wait_for 'audiolog .* ev=block\.[a-z_]+\.fall ' 40 || { echo "  FAIL  no block fall sound logged after a 12 block fall"; ERR=1; }
    sleep 3
    echo "data get entity WeatherA Health" >&3
    sleep 2
    HP=$(grep -E 'WeatherA has the following entity data' "$W/server.log" | tail -1 | sed 's/.*data: //; s/f$//')
    echo "  health after fall: $HP"
    awk -v h="${HP:-20}" 'BEGIN{exit !(h+0 < 19)}' || { echo "  FAIL  no fall damage (the fall did not happen)"; ERR=1; }
    NBLK=$(tail -n +"$((FALL_FROM + 1))" "$W/a.out" | grep -cE 'audiolog .* ev=block\.[a-z_]+\.fall ')
    NENT=$(tail -n +"$((FALL_FROM + 1))" "$W/a.out" | grep -cE 'audiolog .* ev=entity\.player\.(small|big)_fall ')
    echo "  fall sounds: block=$NBLK entity=$NENT"
    [ "$NBLK" = 1 ] || { echo "  FAIL  expected exactly one block fall sound, got $NBLK"; ERR=1; }
    [ "$NENT" = 1 ] || { echo "  FAIL  expected exactly one entity fall sound, got $NENT"; ERR=1; }
    grep -qE 'audiolog .* ev=entity\.player\.big_fall ' "$W/a.out" || { echo "  FAIL  a 12 block fall must play entity.player.big_fall"; ERR=1; }
    echo "execute at WeatherA run fillbiome ~-8 ~-3 ~-8 ~8 ~3 ~8 minecraft:desert" >&3
    wait_for 'mcplay: biomes updated chunks=[1-9]' 30 || { echo "  FAIL  fillbiome did not reach the client (no chunk_biomes packet handled)"; ERR=1; }
    echo "execute at WeatherA run fillbiome ~-8 ~-3 ~-8 ~8 ~3 ~8 minecraft:plains" >&3
    wait_for 'mcplay: biomes updated chunks=[1-9][0-9]* total=([2-9]|[1-9][0-9])' 30 || { echo "  FAIL  second fillbiome (back to plains) did not reach the client"; ERR=1; }
fi
echo "weather rain 1000" >&3
wait_for 'weather raining=true rain=1000 ' 40 || { echo "  FAIL  rain level did not reach 1000"; ERR=1; }
wait_for 'audiolog .* ev=weather\.rain ' 40 || { echo "  FAIL  no rain sound logged"; ERR=1; }
echo "weather thunder 1000" >&3
wait_for 'weather raining=true rain=1000 thunder=1000 ' 40 && shot rain || true
wait_for 'weather raining=true rain=1000 thunder=1000 ' 40 || { echo "  FAIL  thunder level did not reach 1000"; ERR=1; }
( for i in $(seq 1 600); do grep -q 'bolt drawn bolts=1' "$W/a.out" 2>/dev/null && { shot bolt; break; }; sleep 0.05; done ) &
SH_PID=$!
# A bolt lives for about half a second, so a client that stalls on a loaded machine misses one: strike again.
for strike in 1 2 3 4 5; do
    echo "execute at WeatherA run summon lightning_bolt ~ ~ ~7" >&3
    wait_for 'lightning new=' 6 && break
done
grep -q 'lightning new=' "$W/a.out" || { echo "  FAIL  lightning bolt entity not seen"; ERR=1; }
wait_for 'bolt drawn bolts=1 boxes=224' 30 || { echo "  FAIL  bolt geometry not drawn (expected 224 boxes)"; ERR=1; }
wait_for 'audiolog .* ev=entity\.lightning_bolt\.thunder ' 20 || { echo "  FAIL  no thunder sound logged"; ERR=1; }
wait_for 'audiolog .* ev=entity\.lightning_bolt\.impact ' 20 || { echo "  FAIL  no lightning impact sound logged"; ERR=1; }
echo "weather clear 1000" >&3
wait_for 'weather raining=false rain=0 ' 60 || { echo "  FAIL  weather did not clear to 0"; ERR=1; }
wait $PP
kill "$SH_PID" 2>/dev/null
if [ -f "$W/bolt.xwd" ]; then
    python3 -I - "$W/bolt.xwd" <<'PY' || ERR=1
import struct, sys
d = open(sys.argv[1], "rb").read()
h = struct.unpack(">25I", d[:100])
hdr, w, ht, bpl, ncol = h[0], h[4], h[5], h[12], h[19]
off = hdr + ncol * 12
bright = 0
for y in range(min(ht, 360)):
    row = d[off + y * bpl: off + y * bpl + min(w, 640) * 4]
    for x in range(0, len(row), 4):
        if min(row[x], row[x + 1], row[x + 2]) >= 235:
            bright += 1
print("  bolt frame: %d emissive pixels" % bright)
if bright < 300:
    print("  FAIL  bolt is not bright (%d pixels >= 235, expected >= 300)" % bright)
    sys.exit(1)
PY
else
    echo "  FAIL  no bolt screenshot"; ERR=1
fi
grep -qiE "invalid|disconnect|kicked|illegal" "$W/server.log" && grep -iE "invalid|disconnect|kicked|illegal" "$W/server.log" | head -3
grep 'weather raining=' "$W/a.out" | sed -n '1p;$p'
grep -E 'mcplay: audio bytes' "$W/a.out" | sed 's/.*sounds=/  audio: sounds=/'
grep 'lightning new=' "$W/a.out" | head -2
grep -E 'audiolog .* ev=(weather\.rain|entity\.lightning_bolt|entity\.player\.(small|big)_fall|block\.[a-z_]+\.fall)' "$W/a.out" | cut -d' ' -f3 | sort | uniq -c
echo stop >&3; sleep 1
[ $ERR -eq 0 ] && echo "RESULT mc-play-weather: ok" || echo "RESULT mc-play-weather: FAIL"
exit $ERR
