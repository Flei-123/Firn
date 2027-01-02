#!/usr/bin/env bash
# tools/mc/play/run_option_effects.sh -- every option shows in the running game: against the real 1.20.1 server the same
# scene is played with default values and with changed ones (biome blend, distortion effects, glint speed and strength,
# notification time, only secure chat, reduced debug info). SCREEN_NEG=1 leaves the values at their defaults in the
# second run; the gate then has to FAIL.
GATE=mc-option-effects
. "$(dirname "${BASH_SOURCE[0]}")/screen_env.sh"
export MCPLAY_CHAT_LOG=1 MCPLAY_CONFIG="$W/m.cfg"
printf 'name=%s\nprotocol=763\n' "$NAME" > "$MCPLAY_CONFIG"
C="$W/client.out"

# ground_shot NAME: a changed blend radius rebuilds every chunk, so wait until no hole shows the sky
ground_shot() {
    local i
    for i in $(seq 1 30); do
        sleep 2; shot "$1"
        python3 -I tools/mc/play/option_effects_check.py "$W" --ground-drawn "$1" && return
    done
    bad "$1: the ground did not finish drawing"
}

# say_hello NAME: a loaded client opens the chat box late and loses the first letters, so try again
say_hello() {
    local i
    for i in 1 2 3; do
        key t; sleep 1.5; xdotool type --delay 40 "hello$1"; key Return
        wait_log "$W/server.log" "<$NAME> hello$1\$" 10 && return
    done
    return 1
}

# run NAME OPTION_LINE...: a fresh client with these options.txt lines; screenshots and log are kept as NAME
run() {
    local label=$1; shift
    printf '%s\n' version:3465 'renderClouds:"false"' "$@" > "$W/options.txt"
    start_client
    sleep 2
    cmd "effect clear $NAME"
    cmd "tp $NAME 0.5 -60 -5.5 0 40"
    # captures the pointer: the client says whether it reads raw motion
    click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
    sleep 4
    ground_shot "$label-ground"
    cmd "tp $NAME 0.5 -60 20.5 0 10"
    sleep 3
    # far enough apart that even a loaded machine has drawn new frames in between
    shot "$label-glint1"; sleep 2.5; shot "$label-glint2"
    cmd "effect give $NAME minecraft:nausea 60"
    sleep 6
    cmd "effect clear $NAME"
    cmd "advancement revoke $NAME everything"
    cmd "advancement grant $NAME only minecraft:story/mine_stone"
    wait_log "$C" 'toast gone after_ms=' 25 || bad "$label: the toast did not leave"
    say_hello "$label" || bad "$label: the chat message did not reach the server"
    sleep 1
    shot "$label-plain"; key F3; sleep 1; shot "$label-debug"; key F3
    cp "$C" "$W/$label.out"
    kill "$CL_PID" "$XV_PID" 2>/dev/null
    wait_log "$W/server.log" "$NAME left the game" 20
    sleep 2
}

export SCREEN_SEED=1
start_server
cmd "gamerule sendCommandFeedback false"
cmd "forceload add -32 -32 31 31"
cmd "fillbiome -32 -64 -32 -1 -49 31 minecraft:jungle"
# the glint needs a model with limbs; a husk does not burn, but peaceful would remove it. A helmet, because
# the arms of a zombie model sway while idle and the head stays still.
cmd "difficulty easy"
cmd "summon minecraft:husk 0.5 -60 23.0 {NoAI:1b,Silent:1b,PersistenceRequired:1b,Rotation:[180f,0f],ArmorItems:[{},{},{},{id:\"minecraft:diamond_helmet\",Count:1b,tag:{Enchantments:[{id:\"minecraft:protection\",lvl:1}]}}]}"

changed=(biomeBlendRadius:7 screenEffectScale:0.0 glintSpeed:0.0 glintStrength:1.0 notificationDisplayTime:3.0
    onlyShowSecureChat:true reducedDebugInfo:true rawMouseInput:false)
[ "${SCREEN_NEG:-0}" = 1 ] && changed=()
run normal biomeBlendRadius:0
run changed "${changed[@]}"
run dark glintStrength:0.0

python3 -I tools/mc/play/option_effects_check.py "$W" || ERR=1
if grep -q 'mouse captured raw=true' "$W/normal.out" && grep -q 'mouse captured raw=false' "$W/changed.out"; then
    ok "raw input off reads the pointer without XInput2 raw motion"
else
    bad "raw input: $(grep -h -m1 'mouse captured' "$W/normal.out" "$W/changed.out" | tr '\n' ' ')"
fi
finish
