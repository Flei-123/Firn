#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/run.sh -- THE SAME PROGRAMS, NATIVE AND AS WEBASSEMBLY
# (round WASM, step 4).
#
# Every program that test.sh runs (tests/*.fi, tests/opt/*.fi,
# examples/*.fi) is built twice per build level -- once for x86_64-linux,
# once for wasm32-browser -- and both are RUN: the native one as a
# process, the WebAssembly one under node (tools/wasm/run.mjs). Standard
# output, standard error and the exit code have to be the same, octet for
# octet. Standard input is empty for both, the working directory is the
# repository for both, exactly as test.sh runs them.
#
# Every program ends in exactly one of four columns:
#
#   SAME      all three outputs identical, in every build level
#   REFUSED   the compiler refused the WebAssembly build AT COMPILE TIME,
#             with a reason (files, sockets, threads, SIMD, inline asm).
#             That is the specified behaviour, not a failure -- but it is
#             counted and every reason is listed.
#   DIFFERENT a build level produced other output: that IS a failure,
#             listed with the first differing lines
#   NATIVE    the native build itself failed -- not this round's business,
#             listed so that nothing disappears from the count
#
# On top of that, three checks of the translation itself:
#   * the text form: `--emit=asm` fed to wat2wasm (wabt) has to give OUR
#     binary octet for octet (name section stripped) -- an independent
#     assembler agreeing with our encoder
#   * the dispatch fallback: the whole series once more with
#     FIRN_WASM_DISPATCH=1 (every function through the loop that
#     irreducible graphs need) -- same outputs required
#   * the collector: tools/wasm/gc_soak.sh
#
# Environment: LEVELS (default "release-fast dev dev-fast release-safe"),
#              JOBS (parallel programs, default 8), W (work directory).
#
# Usage: bash tools/wasm/run.sh [file.fi ...]
set -uo pipefail
# Timeouts scale with the machine load (1x .. 4x): a busy server made the slow dev wasm runs hit the
# fixed 120 s limit (r579). Override: TIME_SCALE=<integer>.
if [ -z "${TIME_SCALE:-}" ]; then
    TIME_SCALE=$(awk -v l="$(cut -d' ' -f1 /proc/loadavg 2>/dev/null || echo 0)" -v c="$(nproc 2>/dev/null || echo 8)" \
        'BEGIN { s = l / (c / 8); if (s < 1) s = 1; if (s > 4) s = 4; printf "%d", s + 0.999 }')
fi
RUN_TIMEOUT=$((120 * TIME_SCALE))
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib"
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
# an own work directory per run (parallel workers shared the fixed /tmp name); removed at the end unless W= is given
if [ -z "${W:-}" ]; then
    W=$(mktemp -d "${TMPDIR:-/tmp}/firn-wasm-run.XXXXXX")
    trap 'rm -rf "$W"' EXIT
fi
export W
LEVELS=${LEVELS:-"release-fast dev dev-fast release-safe"}
JOBS=${JOBS:-8}
export LEVELS ROOT RUN_TIMEOUT
rm -rf "$W"
mkdir -p "$W/res"

if [ $# -gt 0 ]; then
    PROGS="$*"
else
    PROGS=$(ls tests/*.fi tests/opt/*.fi examples/*.fi)
fi

# One program, all levels. Writes $W/res/<id>: first line the verdict.
# The call stack below a panic exists on x86-64 and aarch64 only; the panic line itself is compared.
drop_call_stack() { sed -i -E '/^  at .+ \(.+:[0-9]+\)$/d; /^  \.\.\. [0-9]+ frames omitted$/d' "$1"; }
export -f drop_call_stack

one() {
    local f="$1" id base lvl nd wd flags
    id=$(echo "$f" | tr '/' '_')
    base="$W/$id"
    local verdict="SAME" detail=""
    # A test may declare that it cannot be compared natively vs. WebAssembly
    # ("// wasm_skip: <reason>" in its first 5 lines). Counted as REFUSED with
    # the reason class "skipped", so it stays visible in the report.
    local skip
    skip=$(head -5 "$f" | sed -n 's|^// wasm_skip: *||p' | head -1)
    local target
    target=$(head -5 "$f" | sed -n 's|^// only_target: *||p' | head -1)
    [ -n "$target" ] && [ "$target" != wasm32 ] && skip="only for $target"
    # "// wasm_nostderr: <reason>" (first 5 lines): stdout and exit code are compared, stderr is not
    # (timing-dependent diagnostics, e.g. hole counts that depend on wall-clock budgets).
    local nostderr=0
    head -5 "$f" | grep >/dev/null -c '^// wasm_nostderr:' && nostderr=1
    if [ -n "$skip" ]; then
        printf 'REFUSED\t%s\tskipped -- %s\n' "$f" "$skip" > "$W/res/$id"
        return
    fi
    # r736 (test.sh): a file with `#[test]` functions and NO `fn main` is a testkit file for
    # `firnc --test`; there is no program to build and compare. Counted as skipped, not as a failure.
    if grep -q '^#\[test\]' "$f" && ! grep -q '^fn main' "$f"; then
        printf 'REFUSED\t%s\tskipped -- #[test] testkit file without fn main (run by test.sh via firnc --test)\n' "$f" > "$W/res/$id"
        return
    fi
    for lvl in $LEVELS; do
        flags="--opt-level=$lvl"
        [ "$lvl" = "dev" ] && flags="--no-opt"
        # ROUND 72 (test.sh): these programs exist to show release-fast
        # wrapping; every other level panics on purpose.
        if [ "$lvl" != "release-fast" ] && head -5 "$f" | grep >/dev/null -c '^// only_mode: opt$'; then
            continue
        fi
        # `// not_mode: opt` (test.sh r724): the program proves a run-time check (panic) and has no
        # meaning in release-fast, where nothing is checked. Natively an out-of-bounds read there is a
        # SEGV (exit 139); in the wasm linear memory it is harmless (exit 0) -- an expected divergence
        # that exists only because release-fast has no bounds checks, so the level is skipped.
        if [ "$lvl" = "release-fast" ] && head -5 "$f" | grep >/dev/null -c '^// not_mode: opt$'; then
            continue
        fi
        if ! timeout 300 "$FIRNC" $flags -o "$base.$lvl.nat" "$f" > "$base.$lvl.ncomp" 2>&1; then
            verdict="NATIVE"; detail="native build failed at $lvl: $(head -2 "$base.$lvl.ncomp" | tr '\n' ' ')"
            break
        fi
        if ! timeout 300 "$FIRNC" $flags --target=wasm32-browser -o "$base.$lvl.wasm" "$f" > "$base.$lvl.wcomp" 2>&1; then
            # A program written per machine (`#[arch(..)]`) without a wasm32 half is refused
            # by the architecture selection before the wasm backend is reached.
            if grep -q "has no implementation for the machine 'wasm32'" "$base.$lvl.wcomp"; then
                verdict="REFUSED"
                detail="no wasm32 variant -- $(head -1 "$base.$lvl.wcomp")"
            elif grep -q "wasm32-browser: " "$base.$lvl.wcomp"; then
                verdict="REFUSED"
                # The reason CLASS, from the compiler's own words.
                local first why
                first=$(grep -m1 -o "wasm32-browser: .*" "$base.$lvl.wcomp")
                case "$first" in
                    *"no files"*)         why="files" ;;
                    *"no sockets"*)       why="sockets" ;;
                    *"processes"*)        why="processes" ;;
                    *"thread"*)           why="threads" ;;
                    *"SIMD"*|*"v128"*)    why="SIMD" ;;
                    *"inline assembler"*) why="inline assembler" ;;
                    *)                    why="other" ;;
                esac
                detail="$why -- $first"
            else
                verdict="DIFFERENT"; detail="wasm build failed at $lvl: $(head -3 "$base.$lvl.wcomp" | tr '\n' ' ')"
            fi
            break
        fi
        timeout "$RUN_TIMEOUT" "$base.$lvl.nat" < /dev/null > "$base.$lvl.nout" 2> "$base.$lvl.nerr"
        echo $? > "$base.$lvl.nrc"
        drop_call_stack "$base.$lvl.nerr"
        timeout "$RUN_TIMEOUT" node --stack-size=7800 "$ROOT/tools/wasm/run.mjs" "$base.$lvl.wasm" < /dev/null > "$base.$lvl.wout" 2> "$base.$lvl.werr"
        echo $? > "$base.$lvl.wrc"
        # A program that imports env.dlopen (GL/dynamic-library tests) cannot be loaded by the browser
        # host: the wasm module has an import the host does not provide. Same class as the compile-time
        # refusals: visible as REFUSED "dlopen", not as a divergence.
        if grep -q 'the program imports env\.dlopen' "$base.$lvl.werr"; then
            verdict="REFUSED"
            detail="dlopen -- wasm32-browser: the program imports env.dlopen, which the host does not provide (checked at $lvl)"
            break
        fi
        if [ "$nostderr" = 1 ]; then cp "$base.$lvl.nerr" "$base.$lvl.werr"; fi
        if ! cmp -s "$base.$lvl.nout" "$base.$lvl.wout" || ! cmp -s "$base.$lvl.nerr" "$base.$lvl.werr" \
            || ! cmp -s "$base.$lvl.nrc" "$base.$lvl.wrc"; then
            verdict="DIFFERENT"
            detail="$lvl: exit $(cat "$base.$lvl.nrc")/$(cat "$base.$lvl.wrc")"
            if ! cmp -s "$base.$lvl.nout" "$base.$lvl.wout"; then
                detail="$detail, stdout differs: $(diff "$base.$lvl.nout" "$base.$lvl.wout" | head -3 | tr '\n' ' ' | cut -c1-160)"
            fi
            if ! cmp -s "$base.$lvl.nerr" "$base.$lvl.werr"; then
                detail="$detail, stderr differs: $(diff "$base.$lvl.nerr" "$base.$lvl.werr" | head -3 | tr '\n' ' ' | cut -c1-160)"
            fi
            break
        fi
        # keep the work directory small: the programs of one level go
        rm -f "$base.$lvl.nat" "$base.$lvl.wasm"
    done
    printf '%s\t%s\t%s\n' "$verdict" "$f" "$detail" > "$W/res/$id"
}
export -f one

echo "== 1. native and WebAssembly, octet for octet ($LEVELS) =="
t0=$(date +%s)
printf '%s\n' $PROGS | xargs -P "$JOBS" -I{} bash -c 'one "$@"' _ {}
t1=$(date +%s)
cat "$W"/res/* | sort -k2 > "$W/results.tsv"
total=$(wc -l < "$W/results.tsv")
same=$(grep -c '^SAME' "$W/results.tsv")
refused=$(grep -c '^REFUSED' "$W/results.tsv")
different=$(grep -c '^DIFFERENT' "$W/results.tsv")
native=$(grep -c '^NATIVE' "$W/results.tsv")
echo "   programs:  $total   ($((t1 - t0)) s)"
echo "   SAME:      $same   (stdout, stderr and exit code identical in every level)"
echo "   REFUSED:   $refused   (refused at compile time, with a reason)"
echo "   DIFFERENT: $different"
echo "   NATIVE:    $native   (the native build failed; not counted either way)"
if [ "$refused" -gt 0 ]; then
    echo "   -- refused, by reason:"
    grep '^REFUSED' "$W/results.tsv" | cut -f3 | sed 's/ -- .*//' | sort | uniq -c | sort -rn | sed 's/^/      /'
    grep '^REFUSED' "$W/results.tsv" | cut -f2,3 | sed 's/\t/  /; s/^/      /' | cut -c1-200
fi
if [ "$different" -gt 0 ]; then
    echo "   -- DIFFERENT:"
    grep '^DIFFERENT' "$W/results.tsv" | cut -f2,3 | sed 's/^/      /' | cut -c1-400
fi
if [ "$native" -gt 0 ]; then
    grep '^NATIVE' "$W/results.tsv" | cut -f2,3 | sed 's/^/      /' | cut -c1-200
fi
fail=0
[ "$different" -gt 0 ] && fail=1

echo "== 2. the text form: wat2wasm must give our binary octet for octet =="
if command -v wat2wasm > /dev/null && command -v wasm-strip > /dev/null; then
    n=0; ok=0; bad=""
    for f in $(grep '^SAME' "$W/results.tsv" | cut -f2); do
        id=$(echo "$f" | tr '/' '_')
        "$FIRNC" --opt-level=dev-fast --target=wasm32-browser --emit=asm -o "$W/$id.wat" "$f" 2>/dev/null || continue
        "$FIRNC" --opt-level=dev-fast --target=wasm32-browser -o "$W/$id.cmp.wasm" "$f" 2>/dev/null || continue
        n=$((n + 1))
        w2w_flags=""
        grep -q " shared))" "$W/$id.wat" && w2w_flags="--enable-threads"
        if wat2wasm $w2w_flags "$W/$id.wat" -o "$W/$id.w2w.wasm" 2> "$W/$id.w2w.err" && wasm-strip "$W/$id.cmp.wasm" \
            && cmp -s "$W/$id.cmp.wasm" "$W/$id.w2w.wasm"; then
            ok=$((ok + 1))
        else
            bad="$bad $f"
        fi
        rm -f "$W/$id.wat" "$W/$id.w2w.wasm" "$W/$id.cmp.wasm"
    done
    echo "   $ok of $n modules: wat2wasm(our text) == our binary"
    [ "$ok" = "$n" ] || { echo "   differing:$bad"; fail=1; }
else
    echo "   wat2wasm/wasm-strip not installed -- this check SKIPPED, not passed"
fi

echo "== 3. the dispatch fallback: every function through the loop =="
n=0; ok=0; bad=""
for f in $(grep '^SAME' "$W/results.tsv" | cut -f2); do
    id=$(echo "$f" | tr '/' '_')
    # dev-fast, except for the programs that exist to show release-fast
    # wrapping (`// only_mode: opt`, see test.sh): they have no other
    # native reference.
    lvl=dev-fast
    head -5 "$f" | grep >/dev/null -c '^// only_mode: opt$' && lvl=release-fast
    if [ ! -f "$W/$id.$lvl.nrc" ]; then
        "$FIRNC" --opt-level=$lvl -o "$W/$id.$lvl.nat" "$f" > /dev/null 2>&1 || { bad="$bad $f"; continue; }
        timeout "$RUN_TIMEOUT" "$W/$id.$lvl.nat" < /dev/null > "$W/$id.$lvl.nout" 2> "$W/$id.$lvl.nerr"
        echo $? > "$W/$id.$lvl.nrc"
        drop_call_stack "$W/$id.$lvl.nerr"
        rm -f "$W/$id.$lvl.nat"
    fi
    FIRN_WASM_DISPATCH=1 "$FIRNC" --opt-level=$lvl --target=wasm32-browser -o "$W/$id.disp.wasm" "$f" 2>/dev/null || { bad="$bad $f"; continue; }
    n=$((n + 1))
    timeout "$RUN_TIMEOUT" node --stack-size=7800 tools/wasm/run.mjs "$W/$id.disp.wasm" < /dev/null > "$W/$id.dout" 2> "$W/$id.derr"
    rc=$?
    # `// wasm_nostderr:` (as in step 1): stderr is timing-dependent for this program, do not compare it
    if head -5 "$f" | grep >/dev/null -c '^// wasm_nostderr:'; then cp "$W/$id.$lvl.nerr" "$W/$id.derr" 2>/dev/null; fi
    if [ "$rc" = "$(cat "$W/$id.$lvl.nrc" 2>/dev/null)" ] && cmp -s "$W/$id.dout" "$W/$id.$lvl.nout" \
        && cmp -s "$W/$id.derr" "$W/$id.$lvl.nerr"; then
        ok=$((ok + 1))
    else
        bad="$bad $f"
    fi
    rm -f "$W/$id.disp.wasm"
done
echo "   $ok of $n programs identical to native with FIRN_WASM_DISPATCH=1"
[ "$ok" = "$n" ] || { echo "   differing:$bad"; fail=1; }

echo "== 4. the collector without a stack scan (tools/wasm/gc_soak.sh) =="
if W="$W/soak" bash tools/wasm/gc_soak.sh > "$W/soak.log" 2>&1; then
    sed 's/^/   /' "$W/soak.log" | grep -E 'OK|PASSED|intact|CORRUPT'
else
    sed 's/^/   /' "$W/soak.log"
    fail=1
fi

echo
if [ "$fail" = 0 ]; then
    echo "WASM: $same of $((total - native)) programs run as WebAssembly octet for octet like native ($refused refused with a reason, 0 different)"
    echo "ALL WASM CHECKS PASSED"
else
    echo "WASM CHECKS FAILED"
fi
exit $fail
