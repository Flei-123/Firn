#!/usr/bin/env sh
# SPDX-License-Identifier: MPL-2.0
set -eu
# Usage: install.sh [CHANNEL-URL] [stable|nightly]; `curl .../install.sh | sh` takes both defaults.
URL=${1:-https://playground.fleitec.com/firn}
CHANNEL=${2:-nightly}
CLI=firn
COMPILER=firnc
HOME_ENV=FIRN_HOME
HOME_DIR=.firn
eval "BASE=\${$HOME_ENV:-\$HOME/$HOME_DIR}"
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) PLAT=linux-x86_64 ;;
    Linux-aarch64|Linux-arm64) PLAT=linux-aarch64 ;;
    *) echo "unsupported system $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
# The compiler links with the system's ld; without it the selftest of `install` fails after the download.
if ! command -v ld >/dev/null 2>&1; then
    FIX="install the package 'binutils'"
    for pm in "apt-get:sudo apt-get install -y binutils" "dnf:sudo dnf install -y binutils" \
        "pacman:sudo pacman -S --needed binutils" "zypper:sudo zypper install -y binutils" "apk:sudo apk add binutils"; do
        if command -v "${pm%%:*}" >/dev/null 2>&1; then FIX=${pm#*:}; break; fi
    done
    echo "the linker 'ld' is missing. First: $FIX -- then run this installer again." >&2
    exit 1
fi
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
get() {
    case "$1" in
        file://*) cp "${1#file://}" "$2" ;;
        http://*|https://*) curl -fsSL -o "$2" "$1" ;;
        *) cp "$1" "$2" ;;
    esac
}
get "$URL/$CHANNEL/manifest.json" "$T/manifest.json"
LINE=$(grep "\"$PLAT\"" "$T/manifest.json") || { echo "no build for $PLAT" >&2; exit 1; }
FILE=$(echo "$LINE" | sed 's/.*"file": "\([^"]*\)".*/\1/')
SHA=$(echo "$LINE" | sed 's/.*"sha256": "\([0-9a-f]*\)".*/\1/')
get "$URL/$CHANNEL/$FILE" "$T/$FILE"
echo "$SHA  $T/$FILE" | sha256sum -c - >/dev/null || { echo "SHA-256 mismatch for $FILE" >&2; exit 1; }
mkdir -p "$T/x"
tar -xzf "$T/$FILE" -C "$T/x"
TOOL=$(echo "$T"/x/*/bin/$CLI)
mkdir -p "$BASE/bin"
echo "$PLAT" > "$BASE/platform"
export "$HOME_ENV=$BASE"
"$TOOL" channel "$URL" "$CHANNEL"
"$TOOL" install --channel "$CHANNEL"
ln -sfn ../current/bin/$CLI "$BASE/bin/$CLI"
ln -sfn ../current/bin/$CLI "$BASE/bin/$COMPILER"
# A custom FIRN_HOME is managed by its owner; only the default install edits shell profiles.
MARK="# added by the $CLI installer"
add_line() {
    grep -qF "$MARK" "$1" 2>/dev/null && return 0
    mkdir -p "$(dirname "$1")"
    printf '\n%s %s\n' "$2" "$MARK" >> "$1"
    echo "added $BASE/bin to PATH in $1"
}
add_to_profiles() {
    line="export PATH=\"$BASE/bin:\$PATH\""
    add_line "$HOME/.profile" "$line"
    # bash reads .bash_profile instead of .profile; interactive non-login shells read .bashrc.
    for rc in "$HOME/.bashrc" "$HOME/.bash_profile"; do
        [ ! -f "$rc" ] || add_line "$rc" "$line"
    done
    case "${SHELL:-}" in *zsh) add_line "$HOME/.zshrc" "$line" ;; esac
    [ ! -d "$HOME/.config/fish" ] || add_line "$HOME/.config/fish/conf.d/$CLI.fish" "set -gx PATH \"$BASE/bin\" \$PATH"
}
echo "$CLI installed in $BASE"
case ":$PATH:" in
    *":$BASE/bin:"*) ;;
    *)
        [ "$BASE" != "$HOME/$HOME_DIR" ] || add_to_profiles
        echo "for this terminal: export PATH=\"$BASE/bin:\$PATH\""
        ;;
esac
echo "first program: $CLI new hello && cd hello && $CLI run"
