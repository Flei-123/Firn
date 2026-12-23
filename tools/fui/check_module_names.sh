#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_module_names.sh [root] -- a file name in the fUi trees says what the file does, never
# which work round wrote it (wave5, appw5, appctl_w5).
root="${1:-$(dirname "$0")/../..}"
cd "$root" || exit 2
bad="$(find lib/fui lib/@*/fui tools/fui -type f 2>/dev/null |
    grep -E '/[^/]*(wave[0-9]|appw[0-9]|appctl_w[0-9])[^/]*$')"
if [ -n "$bad" ]; then
    echo "module names: these files are named after a work round, name them by content:"
    echo "$bad"
    exit 1
fi
echo "module names: OK"
