#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Regenerate docs/fui/api.md, the reference of the modules an app imports.
#   bash tools/doc/fui_api.sh            write the file
#   bash tools/doc/fui_api.sh --check    fail when it is stale
set -euo pipefail
cd "$(dirname "$0")/../.."
APP_MODULES=(fui.app fui.appctl fui.appicon fui.appwin fui.appshot fui.kitdata)
out=docs/fui/api.md
[ "${1:-}" != --check ] || out=$(mktemp)
python3 -I tools/doc/firn_doc.py "${APP_MODULES[@]}" --title "fUi app API" -o "$out"
[ "${1:-}" = --check ] || exit 0
trap 'rm -f "$out"' EXIT
cmp -s "$out" docs/fui/api.md || { echo "docs/fui/api.md is stale: run bash tools/doc/fui_api.sh" >&2; exit 1; }
