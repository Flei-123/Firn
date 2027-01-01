#!/usr/bin/env bash
# tools/mc/play/run_subtitles.sh -- "Show Subtitles" against the real 1.20.1 server: /playsound makes the overlay show the
# translated subtitle of the user's sounds.json. SCREEN_NEG=1 keeps the option off; the gate then has to FAIL at
# "no subtitle for the zombie sound".
GATE=mc-subtitles
. "$(dirname "${BASH_SOURCE[0]}")/screen_env.sh"
export MC_VANILLA_ASSETS=${MC_VANILLA_ASSETS:-/root/.w5/menu-assets}
export MC_VANILLA_INDEX=${MC_VANILLA_INDEX:-5}
export MCPLAY_CONFIG="$W/m.cfg" FIRN_AUDIO=null
[ -d "$MC_VANILLA_ASSETS" ] || { echo "RESULT $GATE: SKIP (no vanilla assets)"; exit 0; }
on=true; [ "${SCREEN_NEG:-0}" = 1 ] && on=false
printf 'name=%s\nprotocol=763\n' "$NAME" > "$MCPLAY_CONFIG"
printf 'version:3465\nshowSubtitles:%s\n' "$on" > "$W/options.txt"

# the synth bank of the client, plus the few vanilla objects this gate needs (downloaded like the launcher does, temp only)
$FIRNC -o "$W/gen" tools/sounds/gen/main.fi 2>"$W/err" && "$W/gen" tools/sounds/mc.json "$W/bank" >/dev/null || fail "sound bank"
export MCPLAY_SOUNDS="$W/bank"
cp -r "$MC_VANILLA_ASSETS" "$W/assets"
for object in sounds.json sounds/mob/zombie/say1.ogg sounds/mob/zombie/say2.ogg sounds/mob/zombie/say3.ogg; do
    hash=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["objects"]["minecraft/" + sys.argv[2]]["hash"])' \
        "$W/assets/indexes/$MC_VANILLA_INDEX.json" "$object")
    mkdir -p "$W/assets/objects/${hash:0:2}"
    curl -sfo "$W/assets/objects/${hash:0:2}/$hash" "https://resources.download.minecraft.net/${hash:0:2}/$hash" || fail "cannot fetch $object"
done
export MC_VANILLA_ASSETS="$W/assets" XDG_CACHE_HOME="$W/cache"

start_server
# start_client turns sound off for the other gates; this one needs the mixer
start_client_with_sound() { MCPLAY_AUDIO_OVERRIDE=1 start_client; }
start_client_with_sound
# the chunks and the sound bank must be there before the first sound
wait_log "$W/client.out" 'vanilla sounds from' 120 || bad "no vanilla sounds loaded"
sleep 3
for i in 1 2 3; do
    cmd "execute at $NAME run playsound minecraft:entity.zombie.ambient hostile $NAME ~-4 ~ ~"
    wait_log "$W/client.out" 'mcplay: subtitles lines=' 3 && break
done
if wait_log "$W/client.out" 'mcplay: subtitles lines=.*newest=Zombie groans' 2; then
    ok "the zombie sound shows its translated subtitle"
    shot subtitles
else
    bad "no subtitle for the zombie sound"
fi
finish
