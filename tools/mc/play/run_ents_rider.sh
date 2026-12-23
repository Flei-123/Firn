#!/usr/bin/env bash
# Entity scenario of the byte-compare harness WITH the rider part (mount a minecart, two teleports
# with a rider, dismount): Firn against the reference client on the real 1.20.1 server (~5 min).
set -uo pipefail
cd "$(dirname "$0")/../../.."
FIRNC=${FIRNC:-compiler/target/release/firnc}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
if ! FIRNLIB="$(pwd)/lib" "$FIRNC" -o "$T/mcclient" demos/mcclient/main.fi 2>"$T/err"; then
    echo "  FAIL  demos/mcclient does not compile"
    head -5 "$T/err"
    exit 1
fi
MC_ENT_RIDER=1 MC_VERSION=1.20.1 bash tools/mcclient/run.sh "$T/mcclient"
