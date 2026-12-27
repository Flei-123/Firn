#!/bin/bash
# ffmpeg as the oracle for media.video.h264enc. usage: check.sh [width height]
set -e
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
W=${1:-642}
H=${2:-362}
FRAMES=24
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
FIRNLIB=$ROOT/lib ${FIRNC:-firnc} --opt-level=release-fast "$ROOT/tools/h264enc/encode.fi" -o "$D/enc"
bad=0
# kind, threads, most bytes of all pictures after the first, in percent of the first.
# The limits sit about 20 % above the measured 642x362 values and only catch regressions; the
# dragging clip starts with a very cheap gradient, hence its high share.
while read -r kind threads percent; do
  python3 -I "$ROOT/tools/h264enc/clips.py" "$kind" "$W" "$H" "$FRAMES" "$D/in.bgra"
  "$D/enc" "$D/in.bgra" "$W" "$H" 30 8000 "$threads" "$D/o.h264" "$D/o.yuv" > "$D/log"
  ffmpeg -nostdin -v error -y -i "$D/o.h264" -fps_mode passthrough -f rawvideo -pix_fmt yuv420p "$D/ref.yuv"
  if ! cmp -s "$D/o.yuv" "$D/ref.yuv"; then echo "DIFF: $kind"; bad=$((bad + 1)); fi
  share=$(awk '{ split($4, b, "="); if (NR == 1) key = b[2]; else rest += b[2] } END { print int(rest * 100 / key) }' "$D/log")
  if [ "$share" -gt "$percent" ]; then echo "TOO LARGE: $kind $share% > $percent%"; bad=$((bad + 1)); fi
  echo "$kind threads=$threads rest=$share%"
done <<LIST
typing 0 20
scrolling 0 320
scrolling 3 320
dragging 0 700
noise 3 900
LIST
echo "h264enc clips bad=$bad"
test $bad -eq 0
