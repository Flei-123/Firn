# Sourced after cases.sh: the test programs as par_each workers. Verdicts travel as
# "@ok" / "@bad" lines, so that the caller counts exactly what a serial loop counted.
. "$(dirname "${BASH_SOURCE[0]}")/../testkit/parallel.sh"

case_tokens() {
    ok() { echo "@ok"; }
    bad() { echo "@bad ${1//$'\n'/\\n}"; }
}

positive_case_worker() {   # $1 = file, $2 = work folder
    local mode
    case_tokens
    WORK=$2
    for mode in opt noopt devfast safe; do run_case "$1" "$mode"; done
    printf '  %-40s  [opt+noopt+devfast+safe]\n' "$1"
}

negative_case_worker() {
    case_tokens
    WORK=$2
    echo "  $1"
    run_neg_case "$1"
}
