#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
LIB_DIR=/usr/local/lib/firn-channels
install -d "$LIB_DIR"
install -m 644 "$HERE/server.py" "$LIB_DIR/server.py"
install -m 644 "$HERE/firn-channels.service" /etc/systemd/system/
systemctl daemon-reload
systemctl enable firn-channels.service
systemctl restart firn-channels.service
