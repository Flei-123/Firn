#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_key_api.sh -- keys reach programs one way only: app.set_keys. Red when a second
# hook comes back (the former app.on_key) or a dialog overwrites the host's key handlers itself.
#     sh tools/fui/check_key_api.sh [directory to scan ...]
cd "$(dirname "$0")/../.."
[ $# -gt 0 ] || set -- lib examples tools
BAD=$(grep -rnE --include='*.fi' 'app\.on_key\(|has_key_hook|\(\*a\)\.hk\.(key|text) *=' "$@")
if [ -n "$BAD" ]; then
    echo "$BAD"
    echo "FAIL: use app.set_keys (lib/fui/app/app_input_hooks.fi)"
    exit 1
fi
echo "KEY API PASSED"
