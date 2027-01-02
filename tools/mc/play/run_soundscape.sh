#!/usr/bin/env bash
# tools/mc/play/run_soundscape.sh -- music, jukebox, biome ambience, cave mood and under water sounds against the real
# 1.20.1 server: the server's biome codec, level events and /stopsound drive the client; the audio goes to a WAV file.
# SCREEN_NEG=1 switches the soundscape feature off; the gate then has to FAIL at "no music started".
GATE=mc-soundscape
. "$(dirname "${BASH_SOURCE[0]}")/screen_env.sh"
export MC_VANILLA_INDEX=${MC_VANILLA_INDEX:-5}
SOUNDS=${MC_SOUND_ASSETS:-/root/.w5/sound-assets}
[ -d "${MC_SOUND_INDEX_SOURCE:-/root/.w5/menu-assets}" ] || { echo "RESULT $GATE: SKIP (no vanilla asset index)"; exit 0; }
bash tools/mc/play/sound_assets.sh "$SOUNDS" music.game music_disc.cat ambient.nether_wastes.loop ambient.nether_wastes.mood \
    ambient.nether_wastes.additions ambient.underwater.loop ambient.underwater.loop.additions ambient.underwater.enter ambient.underwater.exit \
    || fail "sound download"
export MC_VANILLA_ASSETS="$SOUNDS" XDG_CACHE_HOME="$W/cache" MCPLAY_AMBIENT_X=200
export MCPLAY_CONFIG="$W/m.cfg" FIRN_AUDIO="file:$W/sound.wav"
printf 'name=%s\nprotocol=763\n' "$NAME" > "$MCPLAY_CONFIG"
printf 'version:3465\n' > "$W/options.txt"
[ "${SCREEN_NEG:-0}" = 1 ] && export MCPLAY_SOUNDSCAPE_OFF=1
$FIRNC -o "$W/gen" tools/sounds/gen/main.fi 2>"$W/err" && "$W/gen" tools/sounds/mc.json "$W/bank" >/dev/null || fail "sound bank"
export MCPLAY_SOUNDS="$W/bank"
C="$W/client.out"
# expect LABEL PATTERN SECONDS
expect() { if wait_log "$C" "$2" "$3"; then ok "$1"; else bad "$1"; fi; }

start_server
MCPLAY_AUDIO_OVERRIDE=1 start_client
wait_log "$C" 'vanilla sounds from' 120 || bad "no vanilla sounds loaded"

# plains declare no music: the game music starts 100 ticks after joining
if wait_log "$C" 'mcplay: music start event=music.game$' 60; then ok "game music starts"; else bad "no music started"; finish; fi
expect "the track is a vanilla file" 'stream start event=music.game file=music/game/' 2

cmd "stopsound $NAME music"
expect "/stopsound ends the music" 'mcplay: music stopped by the server' 10

# jukebox at eye height two blocks ahead (the client looks level after the teleport), disc in hand
cmd "setblock 0 -59 2 minecraft:jukebox"
cmd "item replace entity $NAME weapon.mainhand with minecraft:music_disc_cat"
cmd "tp $NAME 0.5 -60 0.5 0 0"
sleep 1
use_target
expect "the jukebox plays the disc" 'mcplay: jukebox start disc=music_disc_cat at=0,-59,2 ' 10
expect "the disc is the vanilla record" 'stream start event=music_disc.cat file=records/cat ' 2
server_data "the server's jukebox holds the disc" "data get block 0 -59 2 RecordItem.id" 'music_disc_cat'
volume=$(grep -o 'jukebox start .*volume_milli=[0-9]*' "$C" | tail -1 | sed 's/.*=//')
# 2 blocks from the ear with a reach of 64 blocks
if [ "${volume:-0}" -ge 940 ] && [ "${volume:-0}" -le 975 ]; then ok "volume by distance ($volume)"; else bad "volume by distance (${volume:-none})"; fi
sleep 1; shot now_playing
cmd "setblock 0 -59 2 minecraft:air"
expect "breaking the jukebox ends the record" 'mcplay: jukebox stop at=0,-59,2' 10

# a roofed nether wastes box: loop, additions and the mood sound come from the server's biome codec
cmd "fill -12 -61 -12 12 -53 12 minecraft:stone hollow"
cmd "tp $NAME 0.5 -60 0.5"
cmd "fillbiome -16 -64 -16 15 -49 15 minecraft:nether_wastes"
expect "nether wastes loop" 'ambient loop start event=ambient.nether_wastes.loop' 15
expect "nether wastes additions" 'ambient addition event=ambient.nether_wastes.additions' 60
expect "mood sound in the dark" 'mood sound event=ambient.nether_wastes.mood' 90
cmd "fillbiome -16 -64 -16 15 -49 15 minecraft:plains"
expect "the loop fades out in plains" 'mcplay: ambient loop end' 20

cmd "fill -3 -60 -3 3 -57 3 minecraft:water"
expect "under water loop" 'mcplay: underwater loop start' 15
expect "under water additions" 'mcplay: underwater addition event=ambient.underwater.loop.additions' 60
cmd "fill -3 -60 -3 3 -57 3 minecraft:air"
expect "the under water loop ends in air" 'mcplay: underwater loop end' 20

# a kick ends the session in order: the file sink is written and the counters are printed
cmd "kick $NAME"
expect "the session ends with audio counters" 'mcplay: audio bytes=' 20
sleep 1
python3 -I tools/mc/play/wav_level.py "$W/sound.wav" 300 || bad "the sound file is silent"
finish
