# Sourced. The present state of every input: "<kind><TAB><token><TAB><path>".
# Paths are stored relative to the repository (@) and the work folder (@W), so worktrees share records.
# Needs: ROOT, WORK.

# Entries of a listing that come and go without changing any result.
TESTSKIP_LISTING_NOISE='^(\.test-work.*|\.test-stage.*|__pycache__|.*\.pyc)$'

ts_portable() { sed -e "s#\t${WORK:-/nowork}\([/]\|\$\)#\t@W\1#" -e "s#\t$ROOT\([/]\|\$\)#\t@\1#"; }

ts_local() {
    local p=$1
    case $p in
        @W*) printf '%s' "${WORK:-/nowork}${p#@W}" ;;
        @*) printf '%s' "$ROOT${p#@}" ;;
        *) printf '%s' "$p" ;;
    esac
}

ts_listing_token() {
    ls -A1 -- "$1" 2>/dev/null | grep -vE "$TESTSKIP_LISTING_NOISE" | LC_ALL=C sort | sha256sum | cut -c1-32
}

# stdin: "<kind><TAB><portable path>"; stdout: the same with the current token, sorted.
ts_snapshot() {
    local tmp kind p real token
    tmp=$(mktemp -d) || return 1
    : > "$tmp/files"; : > "$tmp/system"; : > "$tmp/out"
    while IFS=$'\t' read -r kind p; do
        real=$(ts_local "$p")
        if [ ! -e "$real" ]; then token=-
        elif [ "$kind" = M ]; then token=present
        elif [ -d "$real" ]; then
            if [ "$kind" = D ]; then token=$(ts_listing_token "$real"); else token=dir; fi
        elif [ -f "$real" ]; then
            # System tools and libraries are large and only ever replaced: their stat
            # data stands for their version. Everything of the repository is hashed.
            case $p in
                /usr/*|/lib/*|/lib64/*|/bin/*|/sbin/*) printf '%s\t%s\t%s\n' "$kind" "$p" "$real" >> "$tmp/system" ;;
                *) printf '%s\t%s\t%s\n' "$kind" "$p" "$real" >> "$tmp/files" ;;
            esac
            continue
        else token=special
        fi
        printf '%s\t%s\t%s\n' "$kind" "$token" "$p" >> "$tmp/out"
    done
    cut -f3 "$tmp/system" | tr '\n' '\0' | xargs -0 -r stat -L -c '%s.%i.%.9Y %n' -- 2>/dev/null > "$tmp/stats"
    awk -F'\t' 'FNR == NR { i = index($0, " "); stat[substr($0, i + 1)] = substr($0, 1, i - 1); next }
                { t = ($3 in stat) ? stat[$3] : "unreadable"; print $1 "\t" t "\t" $2 }' "$tmp/stats" "$tmp/system" >> "$tmp/out"
    cut -f3 "$tmp/files" | tr '\n' '\0' | xargs -0 -r sha256sum -- 2>/dev/null > "$tmp/sums"
    # An unreadable file gets no sum and therefore never matches a recorded token.
    awk -F'\t' 'FNR == NR { sum[substr($0, 67)] = substr($0, 1, 32); next }
                { t = ($3 in sum) ? sum[$3] : "unreadable"; print $1 "\t" t "\t" $2 }' "$tmp/sums" "$tmp/files" >> "$tmp/out"
    LC_ALL=C sort "$tmp/out"
    rm -rf "${tmp:?}"
}
