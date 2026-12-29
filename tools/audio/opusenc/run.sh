#!/usr/bin/env bash
# tools/audio/opusenc/run.sh -- the Opus encoder against libopus: libopus' decoder has to end every packet in the
# encoder's range state (bit exact), and the sound has to be as close to the original as libopus' own (noise-to-mask).
# Also builds the two Windows programs of the live sound path; they need a real sound device (docs/AUDIO.md).
set -euo pipefail
cd "$(dirname "$0")/../../.."
FIRNC=${FIRNC:-compiler/target/release/firnc}
export FIRNLIB="$PWD/lib"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" --opt-level=release-fast -o "$W/opusenc" tools/audio/opusenc/main.fi
if command -v x86_64-w64-mingw32-ld >/dev/null; then
    "$FIRNC" --target=x86_64-windows -o "$W/live.exe" tools/audio/live/main.fi
    "$FIRNC" --target=x86_64-windows -o "$W/loopback.exe" tools/audio/loopback/main.fi
    echo "live.exe and loopback.exe build"
fi
if ! python3 -c 'import numpy, ctypes; ctypes.CDLL("libopus.so.0")' 2>/dev/null; then
    echo "SKIP numpy or libopus.so.0 is missing"
    exit 0
fi
python3 tools/audio/opusenc/check.py "$W/opusenc"
