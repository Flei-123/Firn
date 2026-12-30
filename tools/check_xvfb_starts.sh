#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Python checks start X servers through tools/xserver.py only: guessed display numbers
# collide between parallel runs.
cd "$(dirname "$0")" || exit 1
found=$(grep -rnE '(Popen\(|\[)"Xvfb"' --include=*.py . | grep -v '^\./xserver\.py:')
[ -z "$found" ] && { echo "  OK    Python checks start Xvfb through tools/xserver.py only"; exit 0; }
printf '  FAIL  start Xvfb with tools/xserver.py instead:\n%s\n' "$found"
exit 1
