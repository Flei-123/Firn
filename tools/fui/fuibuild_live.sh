# SPDX-License-Identifier: MPL-2.0
# Sourced by fuibuild.sh: `fui run --target web` and the `fui dev` loop as live processes.

LIVE_WAIT_POLLS=600

wait_for_log() {
    local log=$1 pattern=$2 count=$3
    for _ in $(seq $LIVE_WAIT_POLLS); do
        [ "$(grep -c -- "$pattern" "$log" 2>/dev/null)" -ge "$count" ] && return 0
        sleep 0.2
    done
    echo "FAIL no '$pattern' (x$count) in $log"
    tail -5 "$log"
    fail=1
    return 1
}

fetch_url() {
    python3 -c 'import sys,urllib.request; urllib.request.urlopen(sys.argv[1], timeout=5).read()' "$1" 2>/dev/null
}

check_run_web() {
    $FUI run probe --target web >"$D/run-web.log" 2>&1 &
    local pid=$! url
    if wait_for_log "$D/run-web.log" "serving http" 1; then
        url=$(grep -o 'http://[^ ]*' "$D/run-web.log")
        fetch_url "$url" && echo "ok   run web serves $url" || { echo "FAIL run web: $url not reachable"; fail=1; }
    fi
    kill "$pid" 2>/dev/null
    wait "$pid" 2>/dev/null
    fetch_url "${url:-http://127.0.0.1:1}" && { echo "FAIL run web left a server behind"; fail=1; }
}

# A native app that stays alive without a display: `--shot` exits, so the loop is checked through the web
# server and the native build through its log lines.
check_dev() {
    local target=$1 log=$D/dev-$1.log marker=$2
    cp probe/main.fi "$D/main.orig"
    TMPDIR=$D $FUI dev probe --target "$target" -- ${3:-} >"$log" 2>&1 &
    local pid=$!
    if wait_for_log "$log" "$marker" 1; then
        echo 'this is not firn' >>probe/main.fi
        wait_for_log "$log" "build failed" 1 && kill -0 "$pid" && echo "ok   dev $target survives a build error"
        cp "$D/main.orig" probe/main.fi
        wait_for_log "$log" "$4" "$5" && echo "ok   dev $target rebuilds after the fix"
    fi
    kill "$pid" 2>/dev/null
    wait "$pid" 2>/dev/null
    cp "$D/main.orig" probe/main.fi
    ! compgen -G "$D/fuidev.*" >/dev/null || { echo "FAIL dev $target left its temporary folder"; fail=1; }
}

check_run_web
check_dev web "serving http" "" "web build updated" 1
check_dev native "started probe" "--shot $D/dev.png" "started probe" 2
