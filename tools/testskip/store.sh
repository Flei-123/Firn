# Sourced. Records of green runs: <store>/<key>/<hash of the body>, several per key
# so that worktrees on different content do not evict each other.
# Needs: snapshot.sh.

TESTSKIP_STORE=${TESTSKIP_DIR:-$HOME/.cache/firn-test-records}
TESTSKIP_VARIANTS=6
TESTSKIP_MAX_MB=${TESTSKIP_MAX_MB:-200}

# A record is "<commit>", one line per input, and "end <checksum>" over all lines before.
ts_intact() {
    local last
    last=$(tail -n 1 -- "$1" 2>/dev/null) || return 1
    [ "$last" = "end $(head -n -1 -- "$1" | sha256sum | cut -c1-32)" ]
}

# Prints the commit of the first intact record of $1 whose inputs are all unchanged.
ts_lookup() {
    local rec body now
    for rec in $(ls -t -- "$TESTSKIP_STORE/$1" 2>/dev/null | grep -vE '^(tmp|never$)' | head -n "$TESTSKIP_VARIANTS"); do
        rec=$TESTSKIP_STORE/$1/$rec
        ts_intact "$rec" || continue
        body=$(sed -e '1d' -e '$d' -- "$rec")
        now=
        [ -z "$body" ] || now=$(printf '%s\n' "$body" | cut -f1,3 | ts_snapshot)
        [ "$now" = "$body" ] || continue
        touch -- "$rec" 2>/dev/null
        head -n 1 -- "$rec"
        return 0
    done
    return 1
}

# ts_store <key> <commit>; stdin: the snapshot of the inputs.
ts_store() {
    local dir=$TESTSKIP_STORE/$1 tmp name
    mkdir -p "$dir" || return 1
    tmp=$(mktemp "$dir/tmp.XXXXXX") || return 1
    { echo "$2"; cat; } > "$tmp" || { rm -f "$tmp"; return 1; }
    name=$(sed 1d "$tmp" | sha256sum | cut -c1-32)
    echo "end $(sha256sum < "$tmp" | cut -c1-32)" >> "$tmp"
    mv -f "$tmp" "$dir/$name"
}

# Oldest records first, down to 80 % of the cap.
ts_prune() {
    [ -d "$TESTSKIP_STORE" ] || return 0
    local used limit=$((TESTSKIP_MAX_MB * 1024))
    used=$(du -sk "$TESTSKIP_STORE" | cut -f1)
    [ "$used" -gt "$limit" ] || return 0
    find "$TESTSKIP_STORE" -type f -printf '%T@ %k %p\n' | sort -n |
        awk -v drop=$((used - limit * 8 / 10)) 'drop > 0 { drop -= $2; print $3 }' |
        xargs -r rm -f --
}
