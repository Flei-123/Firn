# SPDX-License-Identifier: MPL-2.0
# Source this after exporting WINEPREFIX, then call wine_boot once before the first program.
# WHY: creating a prefix takes minutes on a loaded machine (107 s at load 86); inside the time limit
# of the program under test that reads as a failure of the program.
# An existing prefix needs it too when the pointer is under test: a cold Wine sets up its desktop
# on DISPLAY while the first injected moves arrive, and drops them.
wine_boot() {
    timeout 900 /usr/lib/wine/wine64 wineboot -i >/dev/null 2>&1 || { echo "wine prefix did not start" >&2; return 1; }
}
