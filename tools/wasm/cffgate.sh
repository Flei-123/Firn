#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/cffgate.sh -- who links the CFF reader (lib/font/cffslot.fi): a native program without asking; a web
# program only with font.cffenable, and without it a CFF font is refused rather than shown blank.
# Exit 77 = no node or fontTools.
set -eu
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB="$PWD/lib"
command -v node >/dev/null 2>&1 || { echo "CFF GATE: no node"; exit 77; }
python3 -I -c "import fontTools" 2>/dev/null || { echo "CFF GATE: no fontTools"; exit 77; }
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
fail() { echo "CFF GATE FAILED: $1"; exit 1; }
python3 -I tools/wasm/cffgate.py "$W"
for p in plain enabled; do
    "$FIRNC" -o "$W/$p" "$W/$p.fi"
    "$FIRNC" --target=wasm32-browser -o "$W/$p.wasm" "$W/$p.fi"
done
[ "$("$W/plain")" = ink ] || fail "a native program does not read CFF on its own"
[ "$(node tools/wasm/run.mjs "$W/plain.wasm")" = refused ] || fail "the web build opens a CFF font it cannot draw"
[ "$(node tools/wasm/run.mjs "$W/enabled.wasm")" = ink ] || fail "cff_enable does not work on the web"
plain=$(wc -c <"$W/plain.wasm")
enabled=$(wc -c <"$W/enabled.wasm")
# the reader is about 40 KiB of code: a plain build that is not clearly smaller links it after all
[ $((enabled - plain)) -gt 20480 ] || fail "the plain web build links the CFF reader ($plain vs $enabled bytes)"
echo "CFF GATE PASSED (web: $plain bytes without the reader, $enabled with it)"
