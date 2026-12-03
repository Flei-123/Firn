#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
cd "$(dirname "$0")/../../.."
FIRNC=${1:?usage: smoke.sh FIRNC}
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
FIRNLIB=$(pwd)/lib "$FIRNC" tools/release/nightly/smoke.fi -o "$D/smoke"
"$D/smoke" > "$D/out"
printf 'hello\nconsole\nfirn-smoke-ok\n' | diff - "$D/out"
echo "smoke ok"
