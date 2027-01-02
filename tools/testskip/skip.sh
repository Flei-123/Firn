# Sourced. "Skip or run" is decided by the skipper shared by every project of this machine
# (JARVIS, tools/testskip/README.md); this file only points to it. Without it everything runs.
TESTSKIP_SHARED=${TESTSKIP_HOME:-/root/jarvis/tools/testskip}
# The dump programs of the *_compare.sh checks are caches built from sources those checks read.
TESTSKIP_IGNORE_EXTRA='/\.(astdump|semadump|layoutdump|firdump)$'
if [ -r "$TESTSKIP_SHARED/skip.sh" ]; then
    . "$TESTSKIP_SHARED/skip.sh"
else
    TESTSKIP_SHARED=
    testskip_run() { "$@"; }
    ts_commit() { git rev-parse --short HEAD 2>/dev/null || echo unknown; }
    ts_summary() { :; }
    ts_prune() { :; }
    ts_program_skip() { TS_KEY=; return 1; }
    ts_program_exec() { TS_TRACE_DIR=; "$1"; }
    ts_program_done() { :; }
    ts_program_drop() { :; }
fi
