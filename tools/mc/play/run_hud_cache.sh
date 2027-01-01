#!/usr/bin/env bash
# tools/mc/play/run_hud_cache.sh -- the HUD change marker: an untouched HUD is not uploaded again, a changed one reaches the screen.
# SCREEN_NEG=1 leaves out the item the server gives, so the hotbar check has to FAIL.
GATE=hud_cache
. "$(dirname "$0")/screen_env.sh"

# pixels of the hotbar region that differ between two screenshots
hotbar_diff() {
    python3 -I -c "from PIL import Image, ImageChops
box = ($WIN_W // 2 - 182, $WIN_H - 46, $WIN_W // 2 + 182, $WIN_H - 2)
a, b = (Image.open(p).convert('RGB').crop(box) for p in ('$W/$1.png', '$W/$2.png'))
print(sum(1 for p in zip(*[iter(ImageChops.difference(a, b).tobytes())] * 3) if max(p) > 24))"
}

start_server
# The marker sits in the GPU path; the CPU path draws the HUD into every picture anyway.
export MCPLAY_GL=1
SCREEN_RUN_S=120 start_client
wait_log "$W/client.out" 'mcplay: spawn ' 90 || bad "the client did not spawn"
cmd "clear $NAME"
shot before
[ "${SCREEN_NEG:-0}" = 1 ] || cmd "give $NAME minecraft:diamond_block 5"
changed=0
for i in $(seq 1 30); do
    shot after
    changed=$(hotbar_diff before after)
    [ "$changed" -gt 100 ] && break
    sleep 0.2
done
[ "$changed" -gt 100 ] && ok "the given item shows in the hotbar ($changed pixels)" || bad "the hotbar did not change ($changed pixels)"
wait_log "$W/client.out" 'mcplay: hud frames=' 180 || fail "client did not end"
line=$(grep 'mcplay: hud frames=' "$W/client.out")
read -r frames uploads <<< "$(echo "$line" | sed 's/.*frames=\([0-9]*\) .*uploads=\([0-9]*\).*/\1 \2/')"
[ "$frames" -gt 100 ] && [ $((uploads * 3)) -lt "$frames" ] && ok "uploaded only on changes ($line)" || bad "uploaded nearly every picture ($line)"
finish
