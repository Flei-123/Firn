# tools/mc/menu/gate_env.sh -- shared by the menu window gates (sourced): jar settings, Xvfb, mouse, screenshots.
export FIRNLIB="$(pwd)/lib"
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
export MC_VANILLA_ASSETS=${MC_VANILLA_ASSETS:-/root/.w5/menu-assets}
export MC_VANILLA_INDEX=${MC_VANILLA_INDEX:-5}
export MC_VANILLA=1
W=$(mktemp -d); SRV_PID=""; XV_PID=""; ERR=0
cleanup() { [ -n "${MENU_KEEP_DIR:-}" ] && { mkdir -p "$MENU_KEEP_DIR"; cp "$W"/*.out "$W"/*.png "$W"/server.log "$MENU_KEEP_DIR"/ 2>/dev/null; }; exec 3>&- 2>/dev/null; [ -n "$XV_PID" ] && kill "$XV_PID" 2>/dev/null; [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null && sleep 1 && kill -9 "$SRV_PID" 2>/dev/null; rm -rf "$W"; }
trap cleanup EXIT
bad() { echo "  FAIL  $1"; ERR=1; }
menu_xvfb() {
  local dn; dn=$(bash tools/mc/pick_display.sh 90 100)
  Xvfb :$dn -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
  bash tools/mc/wait_display.sh $dn
  export DISPLAY=:$dn
  export FIRN_AUDIO=null MCPLAY_AUDIO=0 MCPLAY_FPS=30 MCPLAY_W=854 MCPLAY_H=480 MCPLAY_LOG=-
}
win() { local i w; for i in $(seq 1 60); do w=$(xdotool search --name mcplay 2>/dev/null | head -1); [ -n "$w" ] && { echo "$w"; return 0; }; sleep 0.5; done; return 1; }
click() { xdotool mousemove --window "$1" "$2" "$3"; sleep 0.25; xdotool mousedown 1; sleep 0.2; xdotool mouseup 1; sleep 0.7; }
erase() { local i; for i in $(seq 1 "$1"); do xdotool key BackSpace; sleep 0.05; done; }
typed() { xdotool type --delay 80 "$1"; sleep 0.4; }
shot() { xwd -id "$1" -silent -out "$W/$2.xwd" && python3 -I tools/mc/menu/xwd_to_ppm.py "$W/$2.xwd" "$W/$2.ppm" && python3 -I -c 'import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])' "$W/$2.ppm" "$W/$2.png"; }
