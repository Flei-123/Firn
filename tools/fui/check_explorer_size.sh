#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_explorer_size.sh -- a page stays short (docs/fui-style.md, "A page like HTML"): the explorer's own files must
# not grow. A line counts once per 120 columns, so lines cannot be saved by writing longer ones. Smaller is welcome: lower the limit.
#   check_explorer_size.sh [folder]
set -euo pipefail

MAX_LINES=405
MAX_BYTES=18604

cd "${1:-$(dirname "${BASH_SOURCE[0]}")/../../examples/fui_apps/explorer}"
files=(explorer.page icons.page explorer.fss main.fi)
lines=$(LC_ALL=C.UTF-8 awk '{ n += length($0) <= 120 ? 1 : int((length($0) + 119) / 120) } END { print n }' "${files[@]}")
bytes=$(cat "${files[@]}" | wc -c)

if [ "$lines" -gt "$MAX_LINES" ] || [ "$bytes" -gt "$MAX_BYTES" ]; then
    echo "  the explorer grew: $lines lines (limit $MAX_LINES), $bytes bytes (limit $MAX_BYTES)" >&2
    exit 1
fi
echo "  explorer size: $lines lines, $bytes bytes   OK"
