#!/usr/bin/env bash
# Integration test in a real VS Code on a headless Linux machine.
#   VSCODE_DIR=<unpacked VS Code> FIRNC=<firnc> bash integration/run.sh
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
EXTENSION=$(cd "$HERE/.." && pwd)
ROOT=$(cd "$EXTENSION/../.." && pwd)
CODE="${VSCODE_DIR:?set VSCODE_DIR to an unpacked VS Code}/code"
FIRNC=$(realpath "${FIRNC:-$ROOT/compiler/target/release/firnc}")

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir "$WORK/vsix"
export FIRNC FIRNLIB="$ROOT/lib" FIRN_TEMPLATES="$ROOT/tools/firn/templates"
# The driver that ships, not the source-tree script.
"$FIRNC" -o "$WORK/firn" "$ROOT/tools/toolchain/firn_main.fi"

# The packaged extension, as users install it (with its dependencies and dap/).
bash "$EXTENSION/package.sh" "$WORK/vsix" >/dev/null
unzip -q "$WORK"/vsix/*.vsix -d "$WORK/unpacked"

mkdir -p "$WORK/user/User" "$WORK/extensions"
printf '{"firn.path": "%s", "firn.compilerPath": "%s", "security.workspace.trust.enabled": false}\n' \
    "$WORK/firn" "$FIRNC" > "$WORK/user/User/settings.json"
(cd "$WORK" && ./firn new console app >/dev/null)

# Root and containers have no user namespace for the Chromium sandbox.
xvfb-run -a "$CODE" --no-sandbox --disable-gpu \
    --user-data-dir="$WORK/user" --extensions-dir="$WORK/extensions" \
    --extensionDevelopmentPath="$WORK/unpacked/extension" \
    --extensionTestsPath="$HERE/index.js" \
    "$WORK/app"
echo "integration: passed"
