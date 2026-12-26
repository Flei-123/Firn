# SPDX-License-Identifier: MPL-2.0
# tools/fui/counted_polls.awk -- prints Python loops that retry a fixed number of times without
# waiting between the tries (used by check_live_waits.sh).
# WHY: each try returns at once when the state is not there yet, so the retries are used up
# before a loaded program has handled its input. Poll with a deadline (x11drv.wait_for).
function close_loop() {
    if (indent >= 0 && leaves && !waits) print where
    indent = -1
}
function depth_of(line) {
    match(line, /^ */)
    return RLENGTH
}
FNR == 1 { close_loop() }
indent >= 0 && $0 !~ /^[[:space:]]*$/ && depth_of($0) <= indent { close_loop() }
indent >= 0 {
    if ($0 ~ /(^|[^_[:alnum:]])(break|return)($|[^_[:alnum:]])/) leaves = 1
    if ($0 ~ /sleep\(|settle\(|wait[_a-z]*\(|select\(/) waits = 1
}
/^ *for _ in range\([0-9]+\):/ {
    close_loop()
    indent = depth_of($0); leaves = 0; waits = 0
    where = FILENAME ":" FNR ": " $0
}
END { close_loop() }
