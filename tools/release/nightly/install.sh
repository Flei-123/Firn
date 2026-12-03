#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
LIB_DIR=/usr/local/lib/firn-nightly
UNIT_DIR=/etc/systemd/system
install -d "$LIB_DIR"
install -m 755 "$HERE/nightly.sh" "$LIB_DIR/nightly.sh"
install -m 644 "$HERE/firn-nightly.service" "$HERE/firn-nightly.timer" "$UNIT_DIR/"
systemctl daemon-reload
systemctl enable --now firn-nightly.timer
systemctl list-timers firn-nightly.timer --no-pager
