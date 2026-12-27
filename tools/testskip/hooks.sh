# Sourced by test.sh (and by each generated stage script): routes every test script
# through testskip_run and prints the totals when the shell ends.
. "$(dirname "${BASH_SOURCE[0]}")/skip.sh"

# Sections redirect into log files; a skip must still be visible on the console.
exec 3>&1
TESTSKIP_SAY_FD=3

TESTSKIP_STATS=$(mktemp "${TMPDIR:-/tmp}/testskip-stats.XXXXXX")
export TESTSKIP_STATS
export TESTSKIP_COMMIT=$(ts_commit)
trap 'ts_summary; rm -f "$TESTSKIP_STATS"; ts_prune' EXIT

# Only calls of repository test scripts are tests; `python3 -c` helpers pass through.
ts_hook() {
    local arg
    for arg in "${@:2}"; do
        case $arg in
            tools/*|test_opt.sh|"$ROOT"/tools/*) testskip_run "$@"; return ;;
        esac
    done
    command "$@"
}

bash()    { ts_hook bash "$@"; }
sh()      { ts_hook sh "$@"; }
python3() { ts_hook python3 "$@"; }
