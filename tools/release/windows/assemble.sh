#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
TOP=${1:?usage: assemble.sh TOP-DIR FIRNC CACHE-DIR}
FIRNC=${2:?usage: assemble.sh TOP-DIR FIRNC CACHE-DIR}
CACHE=${3:?usage: assemble.sh TOP-DIR FIRNC CACHE-DIR}
HERE=$ROOT/tools/release/windows
mkdir -p "$TOP/bin" "$TOP/licenses" "$CACHE"
if [ ! -f "$CACHE/binutils/bin/as.exe" ]; then
    rm -rf "$CACHE/binutils"
    bash "$HERE/fetch_binutils.sh" "$CACHE/binutils.tmp"
    mv "$CACHE/binutils.tmp" "$CACHE/binutils"
fi
cp -r "$CACHE/binutils/bin/." "$TOP/bin/"
cp -r "$CACHE/binutils/licenses/." "$TOP/licenses/"
FIRNLIB="$ROOT/lib" "$FIRNC" --target=x86_64-windows --opt-level=release-safe "$ROOT/tools/fmt/firnfmt.fi" -o "$TOP/bin/firnfmt.exe"
cp "$HERE"/{firn.cmd,firn.ps1} "$TOP/bin/"
cp "$HERE"/{INSTALL.cmd,install.ps1,README.txt} "$TOP/"
cp "$ROOT/LICENSE" "$TOP/licenses/FIRN-LICENSE.txt"
"$ROOT/editors/vscode-firn/package.sh" "$TOP"
