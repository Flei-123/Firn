# Sourced. THE one way a test script works through many files at once.
#
#   par_each <function> [serial table]   items on stdin, one per line
#       Calls "<function> <item> <dir>" with an empty folder per item. The output of all
#       items comes back in input order. An item whose function fails or dies prints
#       "@crash <item>" and makes par_each return 1.
#   par_compare <function> [table]       par_each plus par_tally for a comparison script.
#   par_tally                            stdin: result lines of the workers
#       "+name N"   adds N to the variable name
#       "!name txt" appends txt to the list in name; the first of "differing" also goes to $first
#       "@ok", "@bad msg", "@crash item" call ok/bad of the caller; other lines are printed.
#
# TEST_JOBS (default 8, at most PAR_JOBS_MAX) bounds the items in flight: several stages
# and several projects share one machine.
PAR_JOBS_MAX=16
PAR_SERIAL_TABLE=$(dirname "${BASH_SOURCE[0]}")/serial.tsv

par_jobs() {
    local jobs=${TEST_JOBS:-8}
    [ "$jobs" -le "$PAR_JOBS_MAX" ] || jobs=$PAR_JOBS_MAX
    [ "$jobs" -ge 1 ] || jobs=1
    echo "$jobs"
}

# The items on stdin (one per line) that must not run beside others, by the patterns of $1.
par_serial_items() {
    local patterns
    patterns=$(cut -f1 "$1" | grep -vE '^(#|$)' | paste -sd'|')
    [ -z "$patterns" ] || tr '\n' '\0' | xargs -0 -r grep -lsE -- "$patterns"
}

par_one() {   # $1 = function, $2 = work folder, $3 = index, $4 = item
    local rc=0
    mkdir "$2/$3"
    ( "$1" "$4" "$2/$3" ) > "$2/$3.out" || rc=$?
    echo "$rc" > "$2/$3.rc"
    rm -rf "${2:?}/${3:?}"
}

par_each() {
    local fn=$1 table=${2:-} work jobs i=0 status=0 item
    local -a items live serial=()
    local -A alone=()
    jobs=$(par_jobs)
    work=$(mktemp -d) || return 1
    mapfile -t items
    if [ -n "$table" ]; then
        while IFS= read -r item; do alone[$item]=1; done < <(printf '%s\n' "${items[@]}" | par_serial_items "$table")
    fi
    for i in "${!items[@]}"; do
        if [ -n "${alone[${items[i]:-.}]:-}" ]; then serial+=("$i"); continue; fi
        # Asked anew every time: bash forgets a job that ended during another command, so a
        # counter lowered per `wait -n` only ever grows and the run ends up one at a time.
        while jobs -pr > "$work/live"; mapfile -t live < "$work/live"; [ "${#live[@]}" -ge "$jobs" ]; do
            wait -n || true
        done
        par_one "$fn" "$work" "$i" "${items[i]}" < /dev/null &
    done
    wait
    for i in "${serial[@]}"; do par_one "$fn" "$work" "$i" "${items[i]}" < /dev/null; done
    for i in "${!items[@]}"; do
        cat "$work/$i.out" 2>/dev/null
        # A missing status file means the worker was killed: never count that as green.
        if [ "$(cat "$work/$i.rc" 2>/dev/null)" != 0 ]; then echo "@crash ${items[i]}"; status=1; fi
    done
    rm -rf "${work:?}"
    return "$status"
}

# For scripts that compare two compilers: items on stdin, a dead worker is a difference.
par_compare() {
    bad() { different=$((different + 1)); differing+="\n    $1"; first=${first:-$1}; }
    par_tally < <(par_each "$@")
}

par_tally() {
    local line name value
    while IFS= read -r line; do
        case $line in
            +*) read -r name value <<< "${line#+}"
                printf -v "$name" '%d' $((${!name} + value)) ;;
            !*) name=${line#!}; value=${name#* }; name=${name%% *}
                printf -v "$name" '%s' "${!name}\n    $value"
                [ "$name" != differing ] || [ -n "${first:-}" ] || first=$value ;;
            @ok) ok ;;
            "@bad "*) bad "${line#@bad }" ;;
            "@crash "*) bad "${line#@crash }: the test worker crashed" ;;
            *) printf '%s\n' "$line" ;;
        esac
    done
}
