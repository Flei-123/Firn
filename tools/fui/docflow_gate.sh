#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Files are opened, saved and asked about by lib/fui/docfile.fi only: red when the editor grows a second flow.
set -uo pipefail
cd "$(dirname "$0")/../.."
APP=examples/fui_apps/editor
PATTERN='services\.(open_request|save_request|write_path|read_path|confirm|next)\b|appctl\.confirm'
# the model check plays the system side, so it may write the memory files itself
if grep -rnE "$PATTERN" "$APP" --include='*.fi' --exclude='*_check_main.fi'; then
    echo "  FAIL  the editor bypasses fui.appdoc / fui.docfile"
    exit 1
fi
echo "  editor file flow goes through fui.docfile  OK"
