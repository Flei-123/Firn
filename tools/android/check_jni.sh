#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/android/check_jni.sh -- every JNIEnv call runs with ART's gs (lib/android/artgs.fi). A function of jnicall.fi
# that takes an entry of the JNIEnv table without art_enter crashes x86-64 devices at random (SIGSEGV in compiled Java).
set -euo pipefail
cd "$(dirname "$0")/../.."
bad=$(awk '
    function judge() { if (name != "" && name != "entry" && table && !guarded) print name }
    /^fn [a-z0-9_]+\(/ { judge(); name = $2; sub(/\(.*/, "", name); table = 0; guarded = 0 }
    /entry\(env,/ { table = 1 }
    /artgs\.art_enter\(/ { guarded = 1 }
    END { judge() }
' lib/android/jnicall.fi)
if [ -n "$bad" ]; then
    echo "FAIL: JNIEnv calls without artgs.art_enter in lib/android/jnicall.fi:"; echo "$bad"; exit 1
fi
echo "RESULT jni gs: ok"
