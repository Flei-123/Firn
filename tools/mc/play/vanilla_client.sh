#!/usr/bin/env bash
# tools/mc/play/vanilla_client.sh -- the real 1.20.1 client as picture reference of a world gate. Source after world_env.sh
# and call vanilla_up (after world_up, on the same Xvfb), vanilla_shot <name>, vanilla_down. Needs $VANREF (libraries,
# assets and cp.txt of a launcher installation); without it vanilla_up returns 1.
VANREF=${VANREF:-/root/.w5/vanref}
VAN_PID=""
VAN_NAME=VanA

vanilla_available() { [ -f "$VANREF/cp.txt" ] && [ -d "$VANREF/assets" ] && [ -f "${MC_VANILLA_JAR:-/nonexistent}" ]; }

vanilla_up() {
    vanilla_available || return 1
    local j i
    mkdir -p "$W/nat" "$W/gd"
    for j in $(cd "$VANREF" && find libs -name "*natives-linux.jar"); do unzip -qo "$VANREF/$j" -d "$W/nat" 2>/dev/null; done
    printf '%s\n' skipMultiplayerWarning:true onboardAccessibility:false tutorialStep:none joinedFirstServer:true renderClouds:false \
        "renderDistance:${MC_VIEW:-3}" pauseOnLostFocus:false ${VAN_OPTIONS:-} > "$W/gd/options.txt"
    ( cd "$VANREF" && exec "$JAVA" -Xmx1G -Djava.library.path="$W/nat" -Dorg.lwjgl.librarypath="$W/nat" -cp "$(cat cp.txt):$MC_VANILLA_JAR" \
        net.minecraft.client.main.Main --username "$VAN_NAME" --version 1.20.1 --gameDir "$W/gd" --assetsDir "${VAN_ASSETS:-$VANREF/assets}" --assetIndex 5 \
        --accessToken 0 --uuid 0123456789abcdef0123456789abcdef --userType legacy --width 640 --height 360 \
        --quickPlayMultiplayer "127.0.0.1:$PORT" > "$W/van.out" 2>&1 ) & VAN_PID=$!
    for i in $(seq 1 180); do grep -q "$VAN_NAME joined the game" "$W/server.log" 2>/dev/null && return 0; kill -0 "$VAN_PID" 2>/dev/null || break; sleep 1; done
    tail -15 "$W/van.out"
    return 1
}

# The client's own F2 screenshot: exact framebuffer pixels, independent of where the window sits on the X screen.
vanilla_shot() {
    local dir="$W/gd/screenshots" had i win
    mkdir -p "$dir"
    had=$(ls "$dir" | wc -l)
    win=$(xdotool search --name '^Minecraft' | head -1)
    xdotool windowfocus "$win" 2>/dev/null
    xdotool key F2
    for i in $(seq 1 50); do [ "$(ls "$dir" | wc -l)" -gt "$had" ] && break; sleep 0.2; done
    sleep 1
    cp "$dir/$(ls -t "$dir" | head -1)" "$W/$1.png"
}

# Waits until no toast (dark blue box, top right) covers the picture; join notices stay for some seconds.
vanilla_calm() {
    local i n
    for i in $(seq 1 60); do
        vanilla_shot calm
        n=$(python3 -I -c 'import sys; from PIL import Image; im = Image.open(sys.argv[1]).convert("RGB").crop((420, 0, 640, 60)); print(sum(1 for r, g, b in im.getdata() if r < 45 and b > r + 30))' "$W/calm.png" 2>/dev/null)
        [ "${n:-9999}" -lt 200 ] && [ "$i" -gt 5 ] && return 0
        sleep 1
    done
    return 1
}

vanilla_down() {
    [ -n "$VAN_PID" ] && kill "$VAN_PID" 2>/dev/null && wait "$VAN_PID" 2>/dev/null
    VAN_PID=""
}
