#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# ONE THEME READER. Theme files are read by lib/fui/themeio/ and nowhere else.
# A second reader has to know the key names: it compares against them (a byte
# array holding one key) or keeps them in a list. Both turn this gate red, as
# does a new place that opens theme or preset files by their extension.
# Editors and converters that SET keys (themefill.doc_set_*) pass string values,
# not byte tables, and are not matched.
set -euo pipefail
cd "$(dirname "$0")/../.."

KEYS='surface_raised|text_on_accent|field_focus|button_hover|r_button|sep_strength|taskbar_alpha|dark_scheme'
KEY_TABLE="\[u8; *[0-9]+\] *= *\"($KEYS)(\\\\0)?\"|\[u8; *[0-9]+\] *= *\"[^\"=]*(surface_raised button|r_window r_panel|taskbar_alpha window_alpha)"
EXTENSION='"\.(theme|preset)(\\0)?"'

scan() {
    grep -rnE --include='*.fi' "$KEY_TABLE|$EXTENSION" "$@" | grep -v '^lib/fui/themeio/' || true
}

probe=$(mktemp -d)
trap 'rm -rf "$probe"' EXIT
printf 'static W: [u8; 15] = "surface_raised\\0"\n' > "$probe/key.fi"
printf 'static T: [u8; 25] = "base surface_raised button"\n' > "$probe/table.fi"
printf 'let ext: str = ".preset"\n' > "$probe/ext.fi"
if [ "$(scan "$probe" | wc -l)" -ne 3 ]; then
    echo "  FAIL theme reader gate: its own negative control is not caught"
    exit 1
fi

found=$(scan lib examples demos tools)
if [ -n "$found" ]; then
    echo "  FAIL a second theme reader (use lib/fui/themeio):"
    echo "$found"
    exit 1
fi
echo "  one theme reader: lib/fui/themeio OK"

# OrientOS reads theme files in the kernel profile: an import of str, heap or
# fui.theme in the parser or writer would push it back to a reader of its own.
printf 'profile kernel\n\nimport fui.themeio.themeparse\nimport fui.themeio.themewrite\n\nfn kmain() {\n}\n' > "$probe/core.fi"
if ! FIRNLIB=$PWD/lib "${FIRNC:-compiler/target/release/firnc}" --emit=asm -o "$probe/core.s" "$probe/core.fi"; then
    echo "  FAIL the theme reader no longer builds in the kernel profile"
    exit 1
fi
echo "  theme reader builds in the kernel profile OK"
