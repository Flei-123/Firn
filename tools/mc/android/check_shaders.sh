#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/android/check_shaders.sh -- every GL shader compiles as GLSL ES 3.20 and 3.00, with exactly the headers
# lib/@android/gpu/gl_dialect.fi puts in front of it. Needs glslangValidator; takes seconds, no device.
set -euo pipefail
cd "$(dirname "$0")/../../.."
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
fail=0
for header in ES32_HEADER ES30_HEADER; do
    sed -n "s/^const $header: str = \"\(.*\)\"$/\1/p" lib/@android/gpu/gl_dialect.fi > "$W/header.raw"
    [ -s "$W/header.raw" ] || { echo "FAIL: $header not found in gl_dialect.fi"; exit 1; }
    for src in lib/gpu/*_vs.glsl lib/gpu/*_fs.glsl; do
        stage=vert
        case $src in *_fs.glsl) stage=frag ;; esac
        { printf '%b' "$(cat "$W/header.raw")"; echo; tail -n +2 "$src"; } > "$W/shader.$stage"
        if ! glslangValidator "$W/shader.$stage" > "$W/log"; then
            echo "FAIL $header $src"; grep ERROR "$W/log" | head -5; fail=1
        fi
    done
done
[ $fail -eq 0 ] && echo "RESULT es shaders: ok"
exit $fail
