#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/sysprefs_live.sh [linux|windows] -- r319: a running window takes over the system's settings.
# Linux: gsettings (keyfile store, own XDG_CONFIG_HOME) on Xvfb. Windows: the registry and SystemParametersInfo
# under Wine. A setting the platform here cannot change is printed as "not testable", never counted as passed.
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$PWD/lib"
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
WHICH=${1:-all}
W=$(mktemp -d "${TMPDIR:-/tmp}/sysprefs.XXXXXX")
PID=""
trap 'kill "$PID" "${XPID:-}" 2>/dev/null || true; WINEPREFIX="$W/prefix" wineserver -k >/dev/null 2>&1 || true; rm -rf "$W"' EXIT
. tools/fui/xvfb.sh
. tools/fui/wineboot.sh
FAILED=0

# waits for a line of the running program that matches the pattern, newer than the last match
SEEN=0
expect() { # label pattern
    for _ in $(seq 100); do
        if tail -n +$((SEEN + 1)) "$W/out.log" | tr -d '\r' | grep >/dev/null -cE "$2"; then
            SEEN=$(wc -l < "$W/out.log")
            echo "  OK    $1"
            return 0
        fi
        sleep 0.2
    done
    echo "  FAIL  $1: want /$2/, last: $(tail -1 "$W/out.log")"
    FAILED=1
}

linux_run() {
    command -v Xvfb >/dev/null && command -v gsettings >/dev/null && command -v glib-compile-schemas >/dev/null ||
        { echo "SYSPREFS LINUX: no Xvfb or gsettings -- not testable"; return 0; }
    echo "== Linux (gsettings)"
    local schemas=/usr/share/glib-2.0/schemas
    mkdir -p "$W/schemas" "$W/config"
    cp $schemas/org.gnome.desktop.enums.xml $schemas/org.gnome.desktop.interface.gschema.xml \
        $schemas/org.gnome.desktop.a11y.interface.gschema.xml "$W/schemas/"
    # accent-color came with GNOME 47: add it where the installed schema predates it
    grep -q 'name="accent-color"' "$W/schemas/org.gnome.desktop.interface.gschema.xml" ||
        sed -i '0,/<key /s//<key name="accent-color" type="s"><default>'"'"'blue'"'"'<\/default><\/key>\n    <key /' \
            "$W/schemas/org.gnome.desktop.interface.gschema.xml"
    glib-compile-schemas "$W/schemas"
    export GSETTINGS_SCHEMA_DIR="$W/schemas" GSETTINGS_BACKEND=keyfile XDG_CONFIG_HOME="$W/config"
    "$FIRNC" --opt-level=dev -o "$W/app" tools/fui/sysprefs_live/main.fi
    start_xvfb "$W" 800x600x24
    gsettings set org.gnome.desktop.interface accent-color blue
    HOME="$W" "$W/app" > "$W/out.log" 2>&1 &
    PID=$!
    SEEN=0
    local iface=org.gnome.desktop.interface a11y=org.gnome.desktop.a11y.interface
    expect "the accent at start" 'accent=3584e4 .* motion=160 still=0 text=1000 flat=0'
    gsettings set $iface accent-color red
    expect "accent colour live" 'accent=e62d42 '
    gsettings set $iface enable-animations false
    expect "reduced motion live" 'motion=0 still=1'
    gsettings set $iface enable-animations true
    expect "motion comes back" 'motion=160 still=0'
    gsettings set $iface text-scaling-factor 1.5
    expect "text size live" 'text=1500'
    gsettings set $a11y high-contrast true
    expect "high contrast live" 'base=0 .* flat=1'
    gsettings set $a11y high-contrast false
    expect "high contrast off again" 'accent=e62d42 base=[0-9a-f]{3,} .* flat=0'
    kill "$PID" 2>/dev/null || true
    kill "$XPID" 2>/dev/null || true
    unset GSETTINGS_SCHEMA_DIR GSETTINGS_BACKEND XDG_CONFIG_HOME
}

reg_set() { # key value dword
    wine reg add "$1" /v "$2" /t REG_DWORD /d "$3" /f >/dev/null 2>&1
    wine "$W/poke.exe" >/dev/null 2>&1
}

start_windows_app() {
    kill "$PID" 2>/dev/null || true
    wine "$W/app.exe" > "$W/out.log" 2>&1 &
    PID=$!
    SEEN=0
}

# Wine keeps this switch in the registry, but a process that has read it once does not see a later change: only the
# reading can be checked here (at start), not the live update.
animation_at_start() {
    wine "$W/poke.exe" animation 0 >/dev/null 2>&1
    if [ "$(wine "$W/poke.exe" animation 2>/dev/null | tr -d '\r')" != 0 ]; then
        echo "  SKIP  reduced motion: Wine does not keep SPI animation -- not testable"
        return 0
    fi
    start_windows_app
    expect "reduced motion read at start (live update not testable under Wine)" 'motion=0 still=1'
}

windows_run() {
    [ -x /usr/lib/wine/wine64 ] && command -v Xvfb >/dev/null && command -v x86_64-w64-mingw32-gcc >/dev/null ||
        { echo "SYSPREFS WINDOWS: no Wine, Xvfb or mingw -- not testable"; return 0; }
    echo "== Windows (Wine)"
    export WINEPREFIX="$W/prefix" WINEDEBUG=-all
    "$FIRNC" --opt-level=dev --target=x86_64-windows -o "$W/app.exe" tools/fui/sysprefs_live/main.fi
    x86_64-w64-mingw32-gcc -O1 -o "$W/poke.exe" tools/fui/sysprefs_live/poke.c
    start_xvfb "$W" 800x600x24
    wine_boot
    local dwm='HKCU\Software\Microsoft\Windows\DWM' acc='HKCU\Software\Microsoft\Accessibility'
    local person='HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
    reg_set "$dwm" AccentColor 0xffd77800 # ABGR of 0078d7
    start_windows_app
    expect "the accent at start" 'accent=78d7 '
    reg_set "$dwm" AccentColor 0xff422de6
    expect "accent colour live" 'accent=e62d42 '
    reg_set "$acc" TextScaleFactor 150
    expect "text size live" 'text=1500'
    reg_set "$person" EnableTransparency 0
    expect "transparency off live" 'flat=1'
    reg_set "$person" EnableTransparency 1
    expect "transparency back" 'flat=0'
    reg_set "$person" AppsUseLightTheme 0
    expect "dark mode live" 'accent=e62d42 base=[0-9a-f]+ '
    echo "  SKIP  high contrast: Wine does not keep SPI_SETHIGHCONTRAST -- not testable"
    animation_at_start
}

[ "$WHICH" = windows ] || linux_run
[ "$WHICH" = linux ] || windows_run
[ $FAILED = 0 ] && echo "SYSPREFS LIVE: OK" || echo "SYSPREFS LIVE: FAILED"
exit $FAILED
