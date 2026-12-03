#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
OUT=${1:?usage: fetch_binutils.sh OUT_DIR}
MIRROR=https://mirror.msys2.org/mingw/mingw64
PACKAGES="binutils libwinpthread zlib zstd gettext-runtime libiconv"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$OUT/bin" "$OUT/licenses" "$STAGE/dl"
curl -fsSL "$MIRROR/" > "$STAGE/index.html"
: > "$OUT/licenses/BINUTILS-SOURCES.txt"
for name in $PACKAGES; do
    file=$(grep -o "mingw-w64-x86_64-$name-[0-9][^\"]*\.pkg\.tar\.zst\"" "$STAGE/index.html" | tr -d '"' | sort -V | tail -1)
    curl -fsSL -o "$STAGE/dl/$file" "$MIRROR/$file"
    echo "$file $(sha256sum "$STAGE/dl/$file" | cut -d' ' -f1)" >> "$OUT/licenses/BINUTILS-SOURCES.txt"
    tar --zstd -xf "$STAGE/dl/$file" -C "$STAGE/dl"
done
for f in as.exe ld.exe libwinpthread-1.dll libz-1.dll libzstd.dll libintl-8.dll libiconv-2.dll; do
    cp "$STAGE/dl/mingw64/bin/$f" "$OUT/bin/"
done
cp "$OUT/bin/as.exe" "$OUT/bin/x86_64-w64-mingw32-as.exe"
cp "$OUT/bin/ld.exe" "$OUT/bin/x86_64-w64-mingw32-ld.exe"
cp -r "$STAGE/dl/mingw64/share/licenses/." "$OUT/licenses/"
