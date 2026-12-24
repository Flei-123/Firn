#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/xinput.sh -- the XInput2 touch handshake (tools/fui/xinput_main.fi)
# against a private Xvfb. No finger is played in (no touch device on the
# build machine); see the header of xinput_main.fi for what is checked.
#   bash tools/fui/xinput.sh        (FIRNC, FIRNLIB, W from the env; XINPUT_BIN = a
#                                    program already built)
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-compiler/target/release/firnc}
export FIRNLIB=${FIRNLIB:-$PWD/lib}
W=${W:-$(mktemp -d)}
XIN=${XINPUT_BIN:-$W/xinput}
[ -n "${XINPUT_BIN:-}" ] || "$FIRNC" --opt-level=dev -o "$XIN" tools/fui/xinput_main.fi || exit 1
. tools/fui/xvfb.sh
start_xvfb "$W" 640x480x24 || { echo "xinput: Xvfb did not start"; exit 1; }
"$XIN"
rc=$?
kill "$XPID" 2>/dev/null
exit $rc
