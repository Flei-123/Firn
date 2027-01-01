#!/usr/bin/env bash
# tools/mc/menu/run_options_keys.sh -- every key we write into options.txt is one that vanilla 1.20.1 reads: the key list comes
# from the real net.minecraft.client.Options and the key names from InputConstants, both decompiled from the client jar.
# KEYS_NEG=1 writes one made-up key; the gate then has to FAIL at "vanilla does not read".
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
set -uo pipefail
fail() { echo "  FAIL  $1"; echo "RESULT mc-options-keys: FAIL"; exit 1; }
JAR=${MC_CLIENT_MOJ:-/root/.w5/jars/client-1.20.1-mojang.jar}
[ -f "$JAR" ] || { echo "RESULT mc-options-keys: SKIP (no client jar)"; exit 0; }
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
$FIRNC -o "$W/dump" tools/mc/menu/options_dump.fi 2>"$W/err" || { head -10 "$W/err"; fail "options_dump.fi does not compile"; }
"$W/dump" > "$W/ours.txt" || fail "dump failed"
[ "${KEYS_NEG:-0}" = 1 ] && echo 'madeUpKey:1' >> "$W/ours.txt"
MC_MOJ="$JAR" bash tools/mc/wgen/decomp_class.sh net.minecraft.client.Options com.mojang.blaze3d.platform.InputConstants > "$W/vanilla.java" || fail "decompile"
python3 -I tools/mc/menu/options_keys_check.py "$W/vanilla.java" "$W/ours.txt" || fail "options.txt differs from vanilla"
echo "RESULT mc-options-keys: PASS"
