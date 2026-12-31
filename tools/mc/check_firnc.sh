#!/usr/bin/env bash
# tools/mc/check_firnc.sh [firnc] -- r220: refuse a STALE compiler before the GL stages. A firnc built before r167 (thread block behind gs for
# glibc-linked programs) replaces the main thread's fs base when the mesher threads start, so the first Mesa/libGLdispatch TLS access
# (glBindFramebuffer in the first frame of mcplay MCPLAY_GL=1) is a SIGSEGV. tests/2993 is the probe: it must exit 42.
# Fix for a stale binary: build this checkout's compiler. Exit 0 = ok, 1 = stale / broken.
# s12: warns (non-fatal) when the binary is older than the newest compiler/ commit; FIRNC_AUTOBUILD=1 rebuilds it via heavy and re-probes.
set -u
cd "$(dirname "$0")/../.."
FIRNC=${1:-${FIRNC:-}}
. tools/testkit/firnc.sh
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
# newest commit touching compiler/ vs. the binary's mtime
CT=$(git log -1 --format=%ct -- compiler 2>/dev/null || echo 0); BT=$(stat -c %Y "$FIRNC" 2>/dev/null || echo 0)
if [ "${CT:-0}" -gt "$BT" ]; then
    echo "  WARN  check_firnc: $FIRNC (built $(date -d @"$BT" +%F\ %T)) is older than the last compiler commit ($(date -d @"$CT" +%F\ %T)): rebuild with heavy cargo build --release --manifest-path compiler/Cargo.toml"
    if [ "${FIRNC_AUTOBUILD:-0}" = 1 ] && [ "$FIRNC" -ef compiler/target/release/firnc ]; then
        echo "  FIRNC_AUTOBUILD=1: rebuilding"; /root/jarvis/bin/heavy cargo build --release --manifest-path compiler/Cargo.toml 2>&1 | tail -2
    fi
fi
if ! FIRNLIB="$(pwd)/lib" "$FIRNC" -o "$D/probe" tests/2993_dynlib_thread_tls.fi 2>"$D/err"; then
    head -5 "$D/err"; echo "  FAIL  check_firnc: probe 2993 does not compile with $FIRNC"; exit 1
fi
"$D/probe" >/dev/null 2>&1; rc=$?
if [ "$rc" -ne 42 ]; then
    echo "  FAIL  check_firnc: $FIRNC is STALE (tests/2993 exit $rc, want 42): GL stages would SIGSEGV in the first frame."
    echo "        rebuild: heavy cargo build --release --manifest-path compiler/Cargo.toml"
    exit 1
fi
echo "  ok    check_firnc: $FIRNC has the fs/gs thread-block fix (r167)"
