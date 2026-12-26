#!/usr/bin/env bash
# The two kinds of test programs, shared by test.sh and tools/gate/quick.sh.
# The caller provides FIRNC, WORK, ok() and bad().
. "$(dirname "${BASH_SOURCE[0]}")/../testskip/skip.sh"

# ROUND 90: `safe` is the fourth mode, and it is not decoration. The bug of
# that round (regalloc.rs::inst_clobbers) made 117 of these programs fail
# under `--opt-level=release-safe` and 25 under `--opt-level=dev-fast` --
# the DEFAULT level -- and this suite did not notice, because it never ran
# `release-safe` at all and had been green the last time somebody ran it
# before the round that broke it. A build level nobody runs is a build level
# nobody can ship.
run_case() {          # $1 = file, $2 = "opt" | "noopt" | "devfast" | "safe"
    local file="$1" mode="$2"
    local base ext bin flags hdr exp out rc
    base=$(basename "$file" .fi)
    # ROUND 72: a handful of programs exist SPECIFICALLY to prove that
    # `--opt-level=release-fast` wraps/truncates instead of checking (SPEC
    # section 13, `L9`) -- by construction they cast a value that DOES go
    # out of range, which is exactly what dev/dev-fast/release-safe now
    # correctly panic on. `// only_mode: opt` on line 2 opts a program out
    # of the other two modes instead of hiding the truncation it exists
    # to demonstrate behind some other operator.
    if [ "$mode" != "opt" ] && head -5 "$file" | grep -q '^// only_mode: opt$'; then
        return
    fi
    # r724: `// not_mode: opt` on line 2 = a program that proves a run-time check
    # (panic) and therefore cannot run in release-fast, where nothing is checked.
    if [ "$mode" = "opt" ] && head -5 "$file" | grep -q '^// not_mode: opt$'; then
        return
    fi
    # r736: a file with `#[test]` functions and NO `fn main` is a testkit file for
    # `firnc --test` (it must not declare main): run it once (dev-fast) as such.
    if grep -q '^#\[test\]' "$file" && ! grep -q '^fn main' "$file"; then
        [ "$mode" = "devfast" ] || return 0   # (a bare `|| return` returns 1 and set -e killed the whole suite here)
        if [ -n "${NO_TEST_MODE:-}" ]; then echo "$file" >> "${UNSUPPORTED_LOG:-/dev/null}"; return 0; fi
        if "$FIRNC" --test --opt-level=dev-fast -o "$WORK/${base}.tr" "$file" >"$WORK/$base.tr.out" 2>&1; then
            ok
        else
            bad "$file [firnc --test]: failed"
            head -8 "$WORK/$base.tr.out" | sed 's/^/        /' || true
        fi
        return
    fi
    bin="$WORK/${base}.${mode}"
    # ROUND 72: `mode=opt` used to mean "no flag at all", which quietly
    # meant `release-fast` ONLY as long as `OptConfig::default()` itself
    # happened to be `release-fast` -- the very default this round found
    # wrong and fixed to `dev-fast` (DESIGN_GOALS.md line 554, `opt.rs`).
    # After that fix "no flag" stopped exercising `release-fast` at all,
    # silently leaving this suite's own header comment (line 8: "--opt-
    # level=release-fast, --no-opt and --opt-level=dev-fast") untrue and
    # `release-fast`'s unchecked-arithmetic promise (SPEC section 13, `L9`)
    # completely untested by `mode=opt` -- made explicit here instead of
    # relying on whatever the CLI default happens to be today.
    flags="--opt-level=release-fast"
    [ "$mode" = "noopt" ]   && flags="--no-opt"
    [ "$mode" = "devfast" ] && flags="--opt-level=dev-fast"
    [ "$mode" = "safe" ]    && flags="--opt-level=release-safe"

    rc=0
    "$FIRNC" $flags -o "$bin" "$file" >"$WORK/$base.$mode.cerr" 2>&1 || rc=$?
    if [ "$rc" -ne 0 ]; then
        # A compiler may declare a program out of its reach by exit code (stage1.sh).
        case " ${UNSUPPORTED_EXITS:-} " in
            *" $rc "*) echo "$file" >> "${UNSUPPORTED_LOG:-/dev/null}"; return ;;
        esac
        bad "$file [$mode]: compilation failed"
        sed 's/^/        /' "$WORK/$base.$mode.cerr" | head -8 || true
        return
    fi
    if ts_program_skip "$bin" "$file" "$mode"; then ok; return 0; fi
    judge_case "$bin" "$file" "$mode"
}

# Runs a built program and holds it against line 1; a green run is recorded.
judge_case() {        # $1 = binary, $2 = file, $3 = mode
    local bin="$1" file="$2" mode="$3" hdr exp out rc why=""
    hdr=$(head -1 "$file")
    case "$hdr" in
        *expect_out:*)
            exp=${hdr#*expect_out: }
            set +e
            out=$(ts_program_exec "$bin"; printf '\n%s %s' "$?" "$TS_TRACE_DIR")
            set -e
            read -r rc TS_TRACE_DIR <<< "${out##*$'\n'}"
            out=${out%$'\n'*}
            out=${out%"${out##*[!$'\n']}"}
            if [ "$rc" -ne 0 ]; then why="program ended with exit code $rc (expected 0)"
            elif [ "$out" != "$exp" ]; then why="output '$out', expected '$exp'"; fi
            ;;
        *expect_exit:*)
            exp=${hdr#*expect_exit: }
            set +e
            ts_program_exec "$bin" >/dev/null
            rc=$?
            set -e
            [ "$rc" = "$exp" ] || why="exit code $rc, expected $exp"
            ;;
        *)
            bad "$file: no expectation in line 1 (// expect_exit: / // expect_out:)"
            return 0
            ;;
    esac
    # A red run under tracing is judged again without it: the tracer must never decide a test.
    if [ -n "$why" ] && [ -n "$TS_KEY" ]; then
        ts_program_drop
        TESTSKIP=off TS_KEY= judge_case "$bin" "$file" "$mode"
        return 0
    fi
    if [ -z "$why" ]; then
        ok
        ts_program_done "$file" "$mode" 0
    else
        bad "$file [$mode]: $why"
        ts_program_done "$file" "$mode" 1
    fi
}

# One negative program: the compiler has to refuse it with the message and
# position named in line 1, a source marker, and no Rust panic. An optional
# `// args:` in line 2 adds compiler flags (checks that only warn by default).
neg_fail() {          # $1 = file, $2 = reason
    bad "$1: $2"
    head -6 "$WORK/$(basename "$1" .fi).neg.out" | sed 's/^/        /' || true
}

run_neg_case() {      # $1 = file
    local file="$1" hdr exp pos msg out rc want got args
    out="$WORK/$(basename "$file" .fi).neg.out"
    hdr=$(head -1 "$file")
    exp=${hdr#*expect_error: }
    pos=${exp%% *}
    msg=${exp#* }
    args=$(sed -n '2s|^// args: ||p' "$file")
    rc=0
    # Unquoted on purpose: one word per flag.
    "$FIRNC" $args -o "$WORK/$(basename "$file" .fi).neg.bin" "$file" >"$out" 2>&1 || rc=$?
    if [ "$rc" -eq 0 ]; then neg_fail "$file" "the compiler reported NO error (exit 0)"; return; fi
    if grep -qE "panicked at|RUST_BACKTRACE" "$out"; then neg_fail "$file" "a Rust panic instead of a clean error message"; return; fi
    if ! grep -qF ":$pos" "$out"; then neg_fail "$file" "position '$pos' is missing from the message"; return; fi
    if ! grep -qF "$msg" "$out"; then neg_fail "$file" "text '$msg' is missing from the message"; return; fi
    if ! grep -q '\^' "$out"; then neg_fail "$file" "no marker (^) in the message"; return; fi
    case "$(sed -n '2p' "$file")" in
        *expect_error_count:*)
            want=$(sed -n '2p' "$file")
            want=${want#*expect_error_count: }
            got=$(grep -cE '^error(\[F[0-9]+\])?:' "$out")
            if [ "$got" -ne "$want" ]; then neg_fail "$file" "$got errors reported, expected $want"; return; fi
            ;;
    esac
    ok
}
