#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# The theme editor's window is its page file: fails when its generated module is stale or missing, or when a module
# builds interface by hand again. FIRNC and FIRNLIB as for a build.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."
dir=lib/fui/themeedit
hand_built='^import fui\.(lay|elapp|elnode|flex|scene|widget)\b|\bapp\.(button|label|open_box|open_kind_box|spacer)\(|\bappctl\.(segmented|slider|toggle|checkbox|radio|dropdown|spinbox|progress)\('

if [ ! -f "$dir/themeedit.page" ]; then
    echo "  $dir/themeedit.page is missing"
    exit 1
fi
if grep -nE "$hand_built" "$dir"/*.fi; then
    echo "  the theme editor builds interface in code; put it into themeedit.page"
    exit 1
fi
bash tools/fui/pages.sh --check "$dir"
