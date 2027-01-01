#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/orca/run.sh -- a REAL Orca (in a throwaway container) reads a real fUi window.
#   FIRNC=... sh tools/fui/orca/run.sh [out-dir]
# Exit 0 = every spoken line was heard; 77 = no docker or no image (ORCA_BUILD=1 builds it, needs network).
set -u
cd "$(dirname "$0")/../../.." || exit 2
FIRNC="${FIRNC:-firnc}"
IMAGE="${ORCA_IMAGE:-fui-orca:tmp}"
command -v docker >/dev/null 2>&1 || { echo "orca: no docker -- not testable"; exit 77; }
if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
    [ "${ORCA_BUILD:-0}" = "1" ] || { echo "orca: image $IMAGE missing (ORCA_BUILD=1 builds it) -- not testable"; exit 77; }
    docker build -t "$IMAGE" tools/fui/orca || exit 1
fi
D="$(mktemp -d)"
NAME="fui-orca-$$"
trap 'docker rm -f "$NAME" >/dev/null 2>&1; rm -rf "$D"' EXIT
FIRNLIB="$PWD/lib" "$FIRNC" --opt-level=dev -o "$D/app" tools/fui/atspilive_main.fi || { echo "orca: build failed"; exit 1; }
cp tools/fui/orca/session.sh tools/fui/orca/drive.py tools/fui/orca/orca_unbuffered.py tools/fui/orca/libatspi_probe.py "$D/"
# the protocol first (seconds), then what a person would hear (minutes)
R=0
for DRIVER in libatspi_probe.py drive.py; do
    timeout 900 docker run --rm --name "$NAME" --network none -v "$D:/x" "$IMAGE" sh /x/session.sh /x/app /x "/x/$DRIVER" || R=1
done
[ -n "${1:-}" ] && mkdir -p "$1" && cp "$D/orca.log" "$D/app.log" "$1/"
exit $R
