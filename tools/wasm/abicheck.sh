#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/abicheck.sh -- ONE APP ABI FOR EVERY HOST.
#
# An fUi app built with `--target=wasm32-browser` is one .wasm that runs in a browser page, under node
# (tools/wasm/apphost.mjs) and on OrientOS (/bin/wasmhost). This gate holds the Firn half of that promise:
#   1. every examples/fui/*.fi builds for wasm32-browser (the quickstart would be broken otherwise)
#   2. the imports of every built app are in the core tier of tools/wasm/app_abi_imports.txt
#   3. the browser loader demos/webdemo/firn.js defines every name of that list
#   4. the notebook app runs in the node host: type, Save, restart -> the note is back (pixels + storage)
# Controls that must go RED: an app import missing from the list; no Save click -> nothing restored.
# The OrientOS half (same .wasm, same input script, same pixels in QEMU) is tools/wasmhost/abi.sh in the Osum repo.
#
# Usage: bash tools/wasm/abicheck.sh        (FIRNC=<firnc>, default compiler/target/release/firnc)
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-compiler/target/release/firnc}
export FIRNLIB="$PWD/lib"
LIST=tools/wasm/app_abi_imports.txt
FONT=demos/webdemo/DejaVuSans.ttf
SIZE=360x320
W=$(mktemp -d "${TMPDIR:-/tmp}/firn-abicheck.XXXXXX")
trap 'rm -rf "$W"' EXIT
pass=0; fail=0
ok()  { pass=$((pass+1)); echo "  ok   $1"; }
bad() { fail=$((fail+1)); echo "  FAIL $1"; }

# Imports of a .wasm as "module.name" lines.
imports_of() { wasm-objdump -x -j Import "$1" | grep -o '<- .*' | sed 's/^<- //' | sort -u; }
core_of() { sed -n 's/^core //p' "$1" | sort -u; }

echo "== 1. every fUi example builds for wasm32-browser =="
for src in examples/fui/*.fi; do
    name=$(basename "$src" .fi)
    if "$FIRNC" --target=wasm32-browser -o "$W/$name.wasm" "$src" > "$W/$name.log" 2>&1; then
        ok "$name builds"
    else
        bad "$name does not build"; head -3 "$W/$name.log"
    fi
done

echo "== 2. imports are inside the app ABI (core tier) =="
core_of "$LIST" > "$W/core.txt"
for wasm in "$W"/*.wasm; do
    extra=$(imports_of "$wasm" | grep -vxF -f "$W/core.txt" || true)
    [ -z "$extra" ] && ok "$(basename "$wasm"): only core imports" || bad "$(basename "$wasm") imports outside core: $extra"
done
# Control: a list without one needed name must reject the notebook.
grep -v ' env.firn_web_store_set$' "$LIST" > "$W/short.list"
core_of "$W/short.list" > "$W/short-core.txt"
if imports_of "$W/notebook.wasm" | grep >/dev/null -cvxF -f "$W/short-core.txt"; then ok "control: a shortened list rejects the notebook"; else bad "control: shortened list still accepted"; fi

echo "== 3. the browser loader defines every listed name =="
missing=0
for name in $(sed -n 's/^[a-z]* [a-z]*\.//p' "$LIST"); do
    grep -q "$name" demos/webdemo/firn.js || { bad "firn.js lacks $name"; missing=1; }
done
[ $missing = 0 ] && ok "firn.js knows all $(grep -vc '^#' "$LIST") names"

echo "== 4. notebook in the node host: type, Save, restart =="
NB=$W/notebook.wasm
HOST="node tools/wasm/apphost.mjs $NB --font=$FONT --size=$SIZE"
sha() { sed -n 's/.*ppm sha256=\([0-9a-f]*\).*/\1/p'; }
S_EMPTY=$($HOST --ppm=$W/e.ppm | sha)
S_TYPED=$($HOST --data-dir=$W/d1 --input='click:180,82;text:hello' --ppm=$W/t.ppm | sha)
S_SAVED=$($HOST --data-dir=$W/d1 --input='click:180,82;text:hello;click:142,129' --ppm=$W/s.ppm | sha)
S_BACK=$($HOST --data-dir=$W/d1 --ppm=$W/b.ppm | sha)
S_NOSAVE=$($HOST --data-dir=$W/d2 --input='click:180,82;text:hello' --ppm=$W/x.ppm | sha)
S_AFTER_NOSAVE=$($HOST --data-dir=$W/d2 --ppm=$W/y.ppm | sha)
[ -n "$S_EMPTY" ] && [ "$S_EMPTY" != "$S_TYPED" ] && ok "typing changes the picture" || bad "typing did not change the picture"
[ "$S_TYPED" != "$S_SAVED" ] && ok "Save changes the picture (status line)" || bad "Save did not change the picture"
[ "$(cat "$W"/d1/kv/*note 2>/dev/null)" = hello ] && ok "the note is stored in the app data folder" || bad "note not stored"
[ -n "$S_BACK" ] && [ "$S_BACK" != "$S_EMPTY" ] && ok "restart: the saved note comes back" || bad "restart did not restore the note"
[ "$S_AFTER_NOSAVE" = "$S_EMPTY" ] && ok "control: without Save nothing comes back" || bad "control: unsaved text came back"
# Same input twice = same pixels (the gate compares hosts by hash, so the host itself must be deterministic).
[ "$($HOST --data-dir=$W/d3 --input='click:180,82;text:hello;click:142,129' --ppm=$W/s2.ppm | sha)" = "$S_SAVED" ] \
    && ok "the same input gives the same picture" || bad "node host is not deterministic"

echo "== 5. keys after committed text: a host hands text over, it never lends the key buffer =="
# firn_web_text frees its octets. A host that passes the scratch buffer corrupts the app's heap, and this run traps.
if $HOST --data-dir=$W/d4 --input='click:180,82;text:hello;key:Tab;key:Tab' --ppm=$W/k.ppm > "$W/k.log" 2>&1; then
    ok "the app survives Tab after typed text"
else
    bad "the app died on Tab after typed text"; head -3 "$W/k.log"
fi

echo "abicheck: $pass ok, $fail failed"
[ "$fail" = 0 ]
