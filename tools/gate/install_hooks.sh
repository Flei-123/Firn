#!/usr/bin/env bash
# Installs the pre-push hook into the shared git directory, so that every
# worktree of this clone has it. Running it again changes nothing.
set -euo pipefail
cd "$(dirname "$0")/../.."
hook=$(git rev-parse --git-common-dir)/hooks/pre-push
marker="tools/gate/install_hooks.sh"

if [ -e "$hook" ] && ! grep -q "$marker" "$hook"; then
    echo "install_hooks: $hook exists and is not ours, not touched" >&2
    exit 1
fi
mkdir -p "$(dirname "$hook")"
cat > "$hook" <<EOF
#!/bin/sh
# Installed by $marker: the checks of the pushing worktree, if it has them.
script="\$(git rev-parse --show-toplevel)/tools/gate/pre_push.sh"
[ -f "\$script" ] && exec bash "\$script"
exit 0
EOF
chmod +x "$hook"
echo "install_hooks: $hook"
