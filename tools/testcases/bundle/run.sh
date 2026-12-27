#!/usr/bin/env bash
# Runs the test programs named on stdin as bundles and prints those that are NOT proven green.
# A bundle only ever says "green": whatever it cannot build or judge as green goes back to the
# caller, and tools/testcases/run_one.sh decides about it alone.
# Env: FIRNC, FIRNLIB, GATE_JOBS (builds and programs at once, 12), TEST_LEVELS (all four),
#      BUNDLE_CASE_TIMEOUT (120 s), BUNDLE_REPORT (append "<file><TAB><why it left its bundle>").
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/testcases/cases.sh
. tools/testkit/parallel.sh
CASE_TIMEOUT=${BUNDLE_CASE_TIMEOUT:-120}   # seconds; a case that hangs must not hold the run
BUILD_ATTEMPTS=6
export TEST_JOBS=${GATE_JOBS:-12}
# A skip record belongs to the bytes of a test's own program, a bundle has other bytes.
export TESTSKIP=off TS_KEY=

# The same folder for every run of a worktree, or the compile cache never hits (its key holds
# the paths). Outside of the tree, where other checks look at every source file.
DIR=${XDG_CACHE_HOME:-$HOME/.cache}/firn-bundles/$(cksum <<< "$PWD" | cut -d' ' -f1)
TIMES=$DIR.times.tsv
mkdir -p "${DIR%/*}"
exec 9> "$DIR.lock"
if flock -n 9; then rm -rf "$DIR"; mkdir "$DIR"; else DIR=$(mktemp -d); fi
trap 'rm -rf "$DIR"' EXIT

# How long each program ran last time. The slow ones start first, or one of them ends the run alone.
slowest_first() {   # stdin = lines of build_worker
    touch "$TIMES"
    awk -F'\t' 'known { ms[$1] = $2; next } { print ms[$3] + 0 "\t" $0 }' known=1 "$TIMES" known=0 - |
        sort -s -t$'\t' -k1,1nr | cut -f2-
}
remember_times() {   # stdin = "<file><TAB><ms>"
    cat "$TIMES" - | awk -F'\t' '{ ms[$1] = $2 } END { for (f in ms) print f "\t" ms[f] }' > "$TIMES.$$"
    mv "$TIMES.$$" "$TIMES"
}

report() { [ -z "${BUNDLE_REPORT:-}" ] || printf '%s\t%s\n' "$1" "$2" >> "$BUNDLE_REPORT"; }

drop_cases() {   # $1 = bundle, stdin = case numbers
    local number
    while read -r number; do
        sed -i "/\bcase_$number\b/d" "$1/root.fi"
        sed -i "/^$number\t/d" "$1/members.tsv"
    done
}

# The case numbers a failed build blames: the type or module named in the first message,
# else the files the messages point at. None if the messages name only the library.
culprits() {   # $1 = bundle
    local numbers
    numbers=$(grep -m1 -E '^error' "$1/errors" | grep -oE '\bcase_[0-9]+')
    [ -n "$numbers" ] || numbers=$(grep -oE '/case_[0-9]+\.fi:' "$1/errors")
    grep -oE '[0-9]+' <<< "$numbers" | sort -un
}

# Two library modules can clash too: the halves are then built on their own.
split_bundle() {   # $1 = bundle, $2 = new folder for its second half
    cp -a "$1" "$2"
    awk 'NR % 2 { print $1 }' "$1/members.tsv" > "$1/odd"
    awk 'NR % 2 == 0 { print $1 }' "$1/members.tsv" > "$1/even"
    drop_cases "$2" < "$1/odd"
    drop_cases "$1" < "$1/even"
}

# Builds a bundle at $LEVEL; the cases an error blames leave it, then it is tried again.
build_worker() {   # $1 = bundle; prints "<bundle><TAB><number><TAB><file>" per case that is in the program
    local attempt reason
    for ((attempt = 0; attempt < BUILD_ATTEMPTS; attempt++)); do
        [ "$(wc -l < "$1/members.tsv")" -gt 1 ] || return 0
        if "$FIRNC" "$(level_flag "$LEVEL")" -o "$1/program" "$1/root.fi" > "$1/errors" 2>&1; then
            sed "s|^|$1\t|" "$1/members.tsv"
            return 0
        fi
        reason=$(grep -m1 -E '^error|panicked' "$1/errors")
        culprits "$1" > "$1/culprits"
        if [ ! -s "$1/culprits" ]; then
            split_bundle "$1" "$1+$attempt"
            build_worker "$1+$attempt"
            continue
        fi
        awk -F'\t' 'NR == FNR { blamed[$1]; next } $1 in blamed { print $2 }' "$1/culprits" "$1/members.tsv" |
            while read -r file; do report "$file" "$reason"; done
        drop_cases "$1" < "$1/culprits"
    done
    report "$1" "given up: $reason"
}

# Replaces the tracing runner of testskip.
ts_program_exec() { TS_TRACE_DIR=; timeout "$CASE_TIMEOUT" "$1"; }

judge_worker() {   # $1 = line of build_worker; prints it again if the case is green
    local bundle number file red="" started=${EPOCHREALTIME/./}
    IFS=$'\t' read -r bundle number file <<< "$1"
    level_applies "$file" "$LEVEL" || { printf '%s\n' "$1"; return 0; }
    ok() { :; }
    bad() { red=1; report "$file" "$1"; }
    ln -sf program "$bundle/$number"   # the program finds its case in argv[0]
    judge_case "$bundle/$number" "$file" "$LEVEL" 2> /dev/null
    printf '%s\t%s\n' "$file" "$(((${EPOCHREALTIME/./} - started) / 1000))" > "$bundle/$number.ms"
    [ -n "$red" ] || printf '%s\n' "$1"
}

# A case that is red at one level needs no further level: it is judged alone anyway.
keep_green() {   # stdin = lines of judge_worker
    local bundle number file
    for bundle in "$DIR"/plan/bundle_*; do mv "$bundle/members.tsv" "$bundle/planned.tsv"; : > "$bundle/members.tsv"; done
    while IFS=$'\t' read -r bundle number file; do
        printf '%s\t%s\n' "$number" "$file" >> "$bundle/members.tsv"
    done
}

cat > "$DIR/files"
mkdir "$DIR/plan"
if ! python3 -B tools/testcases/bundle/plan.py "$DIR/plan" < "$DIR/files"; then cat "$DIR/files"; exit 0; fi
if ! compgen -G "$DIR/plan/bundle_*" > /dev/null; then cat "$DIR/files"; exit 0; fi
report "plan" "$((SECONDS)) s"
for LEVEL in ${TEST_LEVELS:-opt noopt devfast safe}; do
    ls -d "$DIR"/plan/bundle_* | par_each build_worker | grep -v '^@crash' | slowest_first > "$DIR/built"
    report "built [$LEVEL]" "$SECONDS s"
    par_each judge_worker < "$DIR/built" | grep -v '^@crash' > "$DIR/green"
    report "judged [$LEVEL]" "$SECONDS s"
    keep_green < "$DIR/green"
done
find "$DIR/plan" -name '*.ms' -exec cat {} + | remember_times
cut -f3 "$DIR/green" | sort > "$DIR/green_files"
sort "$DIR/files" | comm -23 - "$DIR/green_files"
