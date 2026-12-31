#!/usr/bin/env bash
# tools/parser_compare.sh -- the parser written in FIRN against the one
# written in RUST, over the whole source corpus.
#
# The YARDSTICK is `firnc0 --emit=ast-canon`: a language-neutral, parenthesised
# form of the syntax tree (compiler/src/ast_canon.rs). Two independent parsers
# produce the same text exactly when they have built the same tree.
#
# Return values of `.astdump`:
#   0  output produced
#   1  syntax error
#   3  the file uses an extension the core parser does not know
#      (`enum`/`match`, error unions, generics, `gc class`, attributes,
#      `comptime`) -- such files are COUNTED, not passed over.
set -uo pipefail
cd "$(dirname "$0")/.."
. tools/testkit/parallel.sh
# A temp directory of its own per run: two simultaneous runs (e.g. the main
# repo and a worktree) otherwise used THE SAME /tmp files and
# overwrote each other's comparison output -- which looked like a
# real difference (round 41).
TMPD=$(mktemp -d)
trap 'rm -rf "$TMPD"' EXIT

FIRNC=compiler/target/release/firnc
DUMP=${ASTDUMP:-./.astdump}

# Rebuild when the dump binary is missing OR sources are younger
if [ ! -x "$DUMP" ] || [ -n "$(find bin lib/firnc1 -name '*.fi' -newer "$DUMP" -print -quit)" ]; then
    rm -f "$DUMP"
    "$FIRNC" bin/astdump.fi -o "$DUMP" || exit 1
fi

# KNOWN DEVIATION -- named separately:
#   tests/590_f64.fi  ->  the literal `1e308`. That is NO parser error
#   but the known floating point rounding case from round 20
#   (tools/lex_compare.sh); the value is already wrong in the token.
#   tests/911_css_parser.fi  ->  a GENERIC CALL whose type argument is a
#   user defined name (`gc_null[Cv]()`). `.astdump` runs the parser WITHOUT
#   the generic table (`par_gen_set` is not called there), and instead of
#   reporting "not core language" (return value 3) it reports a syntax
#   error (return value 1). Minimal reproduction:
#
#       fn main() -> i32 {
#           let a: i32 = gc_null[Cv]()
#           return a
#       }
#
#   The same file with `u32` instead of `Cv` goes through. This is NOT a
#   consequence of the reformatting of round 64: the version out of the base
#   commit a2a2ed4 fails in exactly the same way. It only became visible
#   because this script had been calling `--emit=ast-kanon` since the
#   English migration -- an option that no longer exists, so it compared
#   NOTHING and reported zeros (round 64).
#   tests/7561_error_try_wrap.fi, tests/7565_error_handlers.fi  ->  a `catch`
#   handler block that holds one value: firnc0 keeps the block (`__match#`),
#   firnc1 puts the value itself there. Both programs run with both compilers.
KNOWN="tests/590_f64.fi tests/911_css_parser.fi tests/7561_error_try_wrap.fi tests/7565_error_handlers.fi"

same=0
different=0
known=0
noncore=0
skipped=0
first=""
differing=""

compare_one() {
    local f=$1 TMPD=$2
    # r664: `// firnc1_skip: <why>` in the first lines = a stage-0-only feature (not yet in firnc1).
    if head -n 3 "$f" | grep >/dev/null -c '^// firnc1_skip'; then
        echo "+skipped 1"
        return 0
    fi
    if ! "$FIRNC" --emit=ast-canon "$f" > "$TMPD"/parv_a.txt 2>/dev/null; then
        # firnc0 does not get through itself (module fragment, negative test).
        echo "+skipped 1"
        return 0
    fi
    "$DUMP" "$f" > "$TMPD"/parv_b.txt 2>/dev/null
    rc=$?
    if [ "$rc" -eq 1 ] && head -n 3 "$f" | grep >/dev/null -c '^// diff: neg'; then
        echo "+skipped 1"
        return 0
    fi
    if [ "$rc" -eq 3 ]; then
        echo "+noncore 1"
        return 0
    fi
    # `_fsegNN` are temporaries the parser names after a running node count (text
    # interpolation); the count differs wherever the two parsers build a different
    # NUMBER of helper nodes for the same tree (e.g. `__include_str`). The tree
    # itself is compared exactly, only these names are numbered alike.
    # `__match#NN` counts the same way.
    sed -E 's/(_fseg|__match#)[0-9]+/\1#/g' "$TMPD"/parv_a.txt > "$TMPD"/parv_a.n
    sed -E 's/(_fseg|__match#)[0-9]+/\1#/g' "$TMPD"/parv_b.txt > "$TMPD"/parv_b.n
    if [ "$rc" -eq 0 ] && cmp -s "$TMPD"/parv_a.n "$TMPD"/parv_b.n; then
        echo "+same 1"
        return 0
    fi
    echo "+different 1"
    if echo "$KNOWN" | tr ' ' '\n' | grep >/dev/null -cxF "$f"; then
        echo "+known 1"
    else
        echo "!differing $f (rc=$rc)"
    fi
    return 0
}
par_compare compare_one < <(find tests lib bin bench -name '*.fi' -not -type l -not -path 'tests/stable/*' | sort)

echo "SAME:          $same"
echo "DIFFERENT:     $different   (known and named: $known)"
echo "NOT CORE:      $noncore  (enum/match, error unions, generics, gc, attributes, comptime)"
echo "SKIPPED:       $skipped  (firnc0 does not get through itself)"
if [ -n "$first" ]; then
    echo "first unexpected deviation: $first"
    printf "  all differing files:$differing\n"
    ff=${first%% *}
    "$FIRNC" --emit=ast-canon "$ff" > "$TMPD"/parv_a.txt 2>/dev/null
    "$DUMP" "$ff" > "$TMPD"/parv_b.txt 2>/dev/null
    diff "$TMPD"/parv_a.txt "$TMPD"/parv_b.txt | head -10
    exit 1
fi
exit 0
