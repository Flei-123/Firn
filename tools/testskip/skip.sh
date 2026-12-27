# Sourced. The ONE place that decides "skip or run"; test.sh, run_check.sh and cases.sh ask it.
# Env: TESTSKIP_ALL=1 (run everything, refresh records), TESTSKIP=off, TESTSKIP_DIR, TESTSKIP_STATS.
TESTSKIP_HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=${ROOT:-$(cd "$TESTSKIP_HERE/../.." && pwd)}
. "$TESTSKIP_HERE/snapshot.sh"
. "$TESTSKIP_HERE/store.sh"

# Never part of an input: kernel views and caches that are keyed by content themselves.
TESTSKIP_IGNORE='^/(proc|sys|dev)(/|$)|^/(tmp|dev/shm)$|^/tmp/heavy-run\.[^/]*$|/__pycache__(/|$)|\.pyc$|/\.cache/firn(/|$)|/\.cache/firn-test-records(/|$)|/\.cargo/\.(package-cache|global-cache)|/\.cargo[a-z-]*-lock$'
# Variables that differ between sessions without changing what a test does.
TESTSKIP_VOLATILE='^(PWD|OLDPWD|SHLVL|_|TMPDIR|WORK|TEST_WORK|TEST_STAGE|TEST_STAGE_ACTIVE|HEAVY_.*|INVOCATION_ID|JOURNAL_STREAM|SYSTEMD_EXEC_PID|CLAUDE.*|.*_API_KEY|TESTSKIP.*|STAGE_LOG_DIR|GATE_LOGS|TEST_JOBS|GATE_JOBS)='
# No receiving calls: they tell the parser nothing and a transfer would stop on every packet.
TESTSKIP_NETWORK_CALLS='socket,connect,bind,sendto,sendmsg,sendmmsg'
TESTSKIP_PROGRAM_CALLS="%file,%process,$TESTSKIP_NETWORK_CALLS,getrandom,clock_gettime,gettimeofday,time,times,nanosleep,clock_nanosleep"

ts_can_trace() {
    [ "${TESTSKIP:-}" != off ] && [ -z "${TESTSKIP_ACTIVE:-}" ] && command -v strace >/dev/null 2>&1
}

ts_commit() {
    [ -z "${TESTSKIP_COMMIT:-}" ] || { echo "$TESTSKIP_COMMIT"; return; }
    local c
    c=$(git -C "$ROOT" rev-parse --short HEAD 2>/dev/null) || { echo unknown; return; }
    git -C "$ROOT" diff --quiet HEAD 2>/dev/null || c="$c+local"
    echo "$c"
}

# Everything but the traced files that decides a result: machine, call and environment.
ts_key() {
    { cat /etc/machine-id; uname -r; printf '%s\n' "$@"
      env | grep -E '^[A-Za-z_][A-Za-z0-9_]*=' | grep -vE "$TESTSKIP_VOLATILE" | LC_ALL=C sort
    } 2>/dev/null | sed -e "s#${WORK:-/nowork}#@W#g" -e "s#$ROOT#@#g" | sha256sum | cut -c1-32
}

ts_count() {   # $1 = run|skip|red, $2 = stage|program, $3 = label, $4 = commit
    [ -z "${TESTSKIP_STATS:-}" ] || printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "${4:-}" >> "$TESTSKIP_STATS"
}

ts_summary() {
    [ -s "${TESTSKIP_STATS:-/nowhere}" ] || return 0
    awk -F'\t' '{ n[$2 " " $1]++; if ($1 == "skip") since[$4] = 1 }
        END { for (k = 1; k <= split("stage program", kind, " "); k++) {
                  t = kind[k]
                  printf "testskip %ss: %d run, %d skipped, %d red\n", t, n[t " run"] + n[t " red"], n[t " skip"], n[t " red"] }
              for (c in since) list = list " " c
              if (list != "") print "testskip: skipped, unchanged since" list }' "$TESTSKIP_STATS"
}

# The verdict of always.tsv for a command line: "always", "inner" or nothing.
ts_rule() {
    awk -F'\t' -v cmd="$1" '!/^#/ && NF >= 2 && cmd ~ $2 { print $1; exit }' "$TESTSKIP_HERE/always.tsv"
}

# ts_trace <dir> <strict> <calls> <command...>: runs the command and leaves its inputs in <dir>/inputs.
# The trace goes through a pipe into the parser: a corpus stage writes gigabytes of it.
ts_trace() {
    local dir=$1 strict=$2 calls=$3 parser rc=0
    shift 3
    mkfifo "$dir/trace" || return 2
    awk -v start="$PWD" -v strict="$strict" -v skipre="$TESTSKIP_IGNORE" -f "$TESTSKIP_HERE/parse.awk" \
        < "$dir/trace" > "$dir/inputs" &
    parser=$!
    TESTSKIP_ACTIVE=1 GIT_OPTIONAL_LOCKS=0 strace -f -y -qq --seccomp-bpf -e signal=none -e trace="$calls" \
        -o "$dir/trace" -- "$@" || rc=$?
    # A parser that failed leaves no list of inputs, so nothing gets recorded.
    wait "$parser" || rm -f "$dir/inputs"
    return "$rc"
}

# ts_record <key> <dir of ts_trace>: stores the inputs of a green run, if they are all known.
ts_record() {
    local key=$1 dir=$2 inputs refused changed
    [ -f "$dir/inputs" ] || { TESTSKIP_WHY="the trace was not parsed"; return 1; }
    inputs=$(cat "$dir/inputs")
    refused=$(printf '%s\n' "$inputs" | sed -n 's/^X\t//p' | head -n 1)
    if [ -n "$refused" ]; then TESTSKIP_WHY=$refused; return 1; fi
    # An input edited while the test ran would be recorded in a state the test never saw.
    changed=$(printf '%s\n' "$inputs" | sed -n 's/^R\t//p' | tr '\n' '\0' |
        xargs -0 -r sh -c 'find "$@" -maxdepth 0 -type f -newer "$0" -print 2>/dev/null' "$dir/stamp" | head -n 1)
    if [ -n "$changed" ]; then TESTSKIP_WHY="changed during the run: $changed"; return 1; fi
    printf '%s\n' "$inputs" | grep . | ts_portable | ts_snapshot | ts_store "$key" "$(ts_commit)"
}

ts_plain() {   # runs without a record; $1 = label
    local label=$1 rc=0
    shift
    command "$@" || rc=$?
    ts_count "$([ "$rc" -eq 0 ] && echo run || echo red)" stage "$label"
    return "$rc"
}

ts_green_traced() {   # $1 = key, $2 = label, rest = command; rc of the command
    local key=$1 label=$2 tmp rc=0
    shift 2
    tmp=$(mktemp -d) || return 2
    : > "$tmp/stamp"
    ts_trace "$tmp" 0 "%file,%process,$TESTSKIP_NETWORK_CALLS" "$@" || rc=$?
    if [ "$rc" -eq 0 ]; then
        TESTSKIP_WHY=
        ts_record "$key" "$tmp" || echo "testskip: not recorded ($label): ${TESTSKIP_WHY:-store failed}" >&2
    fi
    rm -rf "${tmp:?}"
    return "$rc"
}

# testskip_run <command...>: skips the command if a green run with the same inputs is recorded.
testskip_run() {
    local label="$*" key since rc=0
    label=${label//$ROOT\//}
    if ! ts_can_trace; then command "$@"; return; fi
    case $(ts_rule "$label") in
        inner) command "$@"; return ;;
        always) ts_plain "$label" "$@"; return ;;
    esac
    key=$(ts_key stage "${PWD}" "$@")
    if [ -z "${TESTSKIP_ALL:-}" ] && since=$(ts_lookup "$key"); then
        echo "skipped, unchanged since $since: $label" >&"${TESTSKIP_SAY_FD:-1}"
        ts_count skip stage "$label" "$since"
        return 0
    fi
    ts_green_traced "$key" "$label" "$@" || rc=$?
    if [ "$rc" -ne 0 ]; then
        echo "testskip: exit $rc under tracing, verdict comes from a plain run: $label" >&2
        ts_plain "$label" "$@"
        return
    fi
    ts_count run stage "$label"
}

# Test programs. The compiler has just built $1, so identical bytes mean: the same program.
# Sets TS_KEY; rc 0 = skip.
ts_program_skip() {   # $1 = binary, $2 = source file, $3 = mode
    TS_KEY=
    ts_can_trace || return 1
    TS_KEY=$(ts_key program "$PWD" "$2" "$3" "$(sha256sum < "$1")" "$(head -n 5 -- "$2")")
    # These very bytes were refused before (clock, sockets, threads): tracing them again is waste.
    if [ -e "$TESTSKIP_STORE/$TS_KEY/never" ]; then TS_KEY=; return 1; fi
    [ -z "${TESTSKIP_ALL:-}" ] || return 1
    TS_SINCE=$(ts_lookup "$TS_KEY") || return 1
    ts_count skip program "$2 [$3]" "$TS_SINCE"
}

# Runs a test program; with tracing the inputs it reads end up in $TS_TRACE_DIR.
ts_program_exec() {   # $1 = binary
    TS_TRACE_DIR=
    if [ -z "$TS_KEY" ]; then "$1"; return; fi
    TS_TRACE_DIR=$(mktemp -d) || return 2
    : > "$TS_TRACE_DIR/stamp"
    ts_trace "$TS_TRACE_DIR" 1 "$TESTSKIP_PROGRAM_CALLS" "$1"
}

ts_never() {   # $1 = key, $2 = trace dir; only a property of the program is remembered
    grep -q '^X' "$2/inputs" 2>/dev/null || return 0
    mkdir -p "$TESTSKIP_STORE/$1" && : > "$TESTSKIP_STORE/$1/never"
}

ts_program_drop() {
    [ -z "${TS_TRACE_DIR:-}" ] || rm -rf "${TS_TRACE_DIR:?}"
    TS_TRACE_DIR=
}

ts_program_done() {   # $1 = source file, $2 = mode, $3 = 0 if green
    if [ "$3" -eq 0 ]; then
        ts_count run program "$1 [$2]"
        if [ -n "${TS_TRACE_DIR:-}" ]; then
            TESTSKIP_WHY=
            ts_record "$TS_KEY" "$TS_TRACE_DIR" || ts_never "$TS_KEY" "$TS_TRACE_DIR"
        fi
    else
        ts_count red program "$1 [$2]"
    fi
    ts_program_drop
}
