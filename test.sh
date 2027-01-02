#!/usr/bin/env bash
# The complete test suite for firnc0.
#
# Usage: test.sh [--all] [--stage N]
#   A test whose inputs equal those of its last green run is skipped
#   ("skipped, unchanged since <commit>"; tools/testskip/README.md).
#   --all runs everything and refreshes the records. TESTSKIP=off disables both.
#
# Sequence:
#   1. Build the compiler (cargo build --release) -- warnings are reported.
#   2. Module tests of the compiler (cargo test --release).
#   3. Every program in tests/, tests/opt/ and examples/ is compiled in ALL
#      FOUR build levels plus --no-opt (--opt-level=release-fast,
#      --opt-level=release-safe, --opt-level=dev-fast, --no-opt),
#      assembled, linked,
#      RUN, and the exit code resp. the standard output is checked against the
#      expectation in line 1 (// expect_exit: N  resp.  // expect_out: TEXT).
#   4. Every program in tests/neg/ has to stop with an exit code != 0 and print
#      the expected message with a line:column (// expect_error: L:C TEXT).
#      A Rust panic counts as a failure.
#   5. Proof of the optimiser (test_opt.sh: FIR before/after).
#   6. Proof of the result-location guarantee (tools/result_location/run.sh:
#      frame sizes in the emitted assembly).
#   7. Architecture check: field access is separated from the memory location
#      (tools/layers/run.sh, a precondition for SoA).
#   8. Symbol naming scheme: reserved prefix, room for the
#      ABI version, modules free of collisions (tools/symbole/run.sh).
#   8b. The atomic primitive `__atomic_add` really produces a
#      `lock xadd` -- in three build stages and in both compilers, with a
#      counter-check (tools/atomic/run.sh, round 47).
#   8b2. Build time environment variables (`__env_or`/`__env_has`): default
#      and set, the program without an environment, the allow list, the
#      manifest -- in both compilers (tools/env/run.sh, ROUND FIRN-ENV).
#   8c. Interface bounds dispatch STATICALLY: no indirect call,
#      no method table -- counter-check with `dyn I`, both compilers
#      (tools/bounds/run.sh, round 50).
#   8d. Functions as values (round 58): a DIRECT call stays a direct
#      `call`, a call through a function value is exactly one `call rax`,
#      a closure without captures allocates nothing -- in both compilers
#      and with counter-checks (tools/fnval/run.sh).
#  81. Compression (tools/compress/run.sh): lib/compress against libzstd, liblzma, libbrotli, libbz2,
#      liblz4 and zlib in both directions, hostile inputs, dictionaries, net.http Content-Encoding,
#      the AArch64 build under qemu and the Windows build under Wine (docs/COMPRESSION.md).
#   9. HTML5 tokenizer (lib/html/, in Firn) against the official
#      html5lib test suite: the exact quota out of 6,810 cases, the limit in
#      tools/tokenizer/minquota.txt (tools/tokenizer/run.sh).
#   9b. HTML tree construction and the DOM core (lib/browser/, in Firn) against
#      the own cases from the WHATWG standard, against real pages and
#      in a soak run with a counter-check (tools/html/run.sh, docs/ROUND54.md).
#   9c. CSS: syntax, selectors and cascade (lib/css/, in Firn) against the
#      official suite css-parsing-tests, against own cases and against
#      cssselect2 on real pages (tools/css/run.sh, docs/ROUND60.md).
#   9d. JavaScript: lexer, parser, interpreter and the built in objects
#      (lib/js/, in Firn) against the official suite test262, against node
#      as a second engine, and in an endurance run with a counter check
#      (tools/js/run.sh, docs/ROUND63.md).
#  63. THE PAGE COMES ALIVE (tools/liveb4/run.sh, round B4): the DOM
#      bound into the JavaScript engine, `<script>` really executed with
#      the ordering rules of `async` and `defer`, a per-node dirty mark
#      that narrows the recomputation after a change -- checked against a
#      FULL layout box for box -- and an HTTP/1.1 client in Firn measured
#      against Python's own `http.server` over a real socket. Measured
#      with the OFFICIAL Web Platform Tests of the dom/ area through the
#      unmodified `testharness.js`; files whose harness never finished are
#      counted separately and never as passes. TLS is refused by name.
#      Numbers and limits in docs/ROUNDB4.md.
#  55. A TCP/IP STACK OF ITS OWN (tools/k3net/run.sh, round K3): Ethernet,
#      ARP, IPv4 with checksum and fragment refusal, ICMP, UDP and TCP with
#      all eleven states -- written in Firn, without an allocator, and
#      measured against the LINUX kernel over a veth pair: `ping` answered,
#      `nc` pushing a megaoctet in and back with the same md5, `curl`
#      fetching an HTTP answer, the stack connecting ACTIVELY to a python
#      server, and `tc netem` dropping 5 % in both directions. With the
#      counter-checks: a wrong checksum has to be dropped, an
#      acknowledgement for octets never sent has to be refused, and
#      WITHOUT retransmission the transfer under loss has to stay
#      incomplete.
#  36. Sockets against the OUTSIDE (tools/net/run.sh, round 76): `nc`
#      pushes 1 MiB through an echo server written in Firn and the checksums
#      are compared, `curl` fetches an HTTP answer, sixteen connections run
#      at the same time -- plus the counter-checks (a closed port refuses, a
#      killed server does not leave the client hanging).
#  37. NBT against Notch's reference file (tools/nbt/run.sh, round 76):
#      `bigtest.nbt` is rebuilt out of lib/std/nbt.fi and compared OCTET FOR
#      OCTET, and a second parser in Python reads the same files field for
#      field, in both directions.
#  38. A Minecraft client really gets into the world (tools/mcserver/run.sh,
#      round 76): server list ping, the whole login through to Join Game,
#      the same login dribbled out ONE OCTET PER WRITE, sixteen logins at
#      the same time -- and, if node is there, node-minecraft-protocol as a
#      third implementation nobody here wrote.
#  54. ACCEPTANCE items 6 and 2 (round 95): the build step that reads the
#      Unicode Character Database and produces generated/unicode_tables.fi
#      out of it -- reproducible octet for octet, and checked against an
#      independent parser over all 1,114,112 code points -- and the
#      endurance run of the collector with CHANGING object sizes, with the
#      counter-check that has to grow (tools/ucd/build.sh,
#      tools/gc_soak/run.sh).
#  41. The standard library of round 81 (tools/stdlib81/run.sh): the hash
#      and the octet keys of the map (a million entries, the longest probe
#      chain MEASURED, an endurance run with a counter-check that must
#      grow), DEFLATE/zlib/gzip in BOTH directions against python3 zlib,
#      gzip and the gunzip binary, JSON against JSONTestSuite and
#      python3 -m json.tool, and lib/std/crypto against 1,919 NIST CAVP
#      vectors, the openssl binary and python3 hashlib. Three build stages.
#  18. Package and project system (tools/packages/run.sh): manifest, search
#      order, visibility, build driver -- in BOTH compilers.
#  19. Freestanding compilation (tools/freestanding/run.sh, round 52):
#      `profile kernel`, inline assembly, MMIO, `#[interrupt]` -- the
#      kernel example becomes an ELF object file WITHOUT undefined
#      symbols, in BOTH compilers, and is linked against a linker script.
#  31. `str` does not leak (tools/strsoak/run.sh, round 70): an endurance
#      run with many short lived concatenations, the RSS of the process
#      measured, plus the counter-check with the collector switched off --
#      in BOTH compilers.
#  30. std.core in a kernel (tools/core/run.sh, round 73): the half of the
#      library that needs neither an allocator nor a system call became a
#      module of its own; `demos/freestanding/kcore.fi` imports it, compiles in
#      the kernel profile to a freestanding ELF object and boots in QEMU.
#      With counter-checks: what still allocates stays forbidden, and a
#      module that only CLAIMS the kernel profile is caught.
#  27. Function values in a STRUCT FIELD (tools/fnfield/run.sh, round 68):
#      `c.hook(a, b)` is exactly ONE `call rax`, a direct call stays a
#      direct `call`, and a METHOD of the same name still wins and stays
#      direct -- in both compilers and with counter-checks.
#  23. The formatter firnfmt (tools/fmt/run.sh, round 64): the whole tree
#      gets formatted, the token stream and the syntax tree stay unchanged,
#      a second run changes nothing, and the shape does not depend on
#      blanks (random test).
#  49. Phi nodes (tools/phi/run.sh, ROUND 92): a loop counter is written on
#      every pass, and until round 92 that meant it stayed in MEMORY -- FIR
#      had no phi nodes, so `mem2reg` could only resolve cells written once.
#      Checked here: the counter really is a phi and its function has no
#      alloca/load/store left; the x86 code did not get LONGER (the copy per
#      back edge has to be folded into the instruction that computes the
#      value, or the round is a regression); aarch64, which has no register
#      allocation to rescue the counter, loses two thirds of the memory
#      accesses in that loop; and three variables rotating in a circle come
#      out right, which is the parallel copy of `phi.rs` doing its job.
#  25. The language server (tools/lsp/run.sh, round 64): `firnc --lsp`
#      speaks the Language Server Protocol; a real client checks
#      diagnostics, definition, hover, completion, rename and formatting.
#  24. Debug information (tools/dwarf/run.sh, round 64): `.debug_info`
#      written by the compiler itself, `gdb` driven in batch mode over two
#      translated Firn programs -- breakpoints, backtrace, `print` of
#      variables, structs, pointers and arrays, with counter-checks.
#  28. The number reader (tools/lexnum/run.sh, round 65): several thousand
#      floating point literals -- halfway cases, subnormals, eight hundred
#      digits -- read by firnc0, firnc1, C strtod and Python. Compared is
#      the BIT PATTERN, and it has to be the same four times.
#  29. The comfort layer of the standard library (tools/strlib/comfort/run.sh,
#      round 69): demos/number_check.fi really runs -- four inputs, the
#      whole output compared -- and the new input layer does not leak:
#      hundreds of thousands of lines through `io.read_text()` with a flat
#      RSS, plus the deliberately leaking counter-check that MUST strike.
#  34. The features of round 66 (tools/js/round66.sh): generators,
#      async/await with the job queue, the private class elements and the
#      endurance run for the new objects -- per feature against test262,
#      with the limits in tools/js/minquota_r66.txt.
#  35. The features of round 74 (tools/js/round74.sh): the long tail of the
#      built in objects, the PATTERN ENGINE (compared against node
#      character for character) and the endurance run for the objects the
#      round adds -- per group against test262, with the limits in
#      tools/js/minquota_r74.txt.
#  40. A pointer into a local cannot leave its frame (tools/escape/run.sh,
#      round 79): the escape analysis of `compiler/src/escape.rs` and
#      `lib/firnc1/escape.fi` against 22 programs that have to be REFUSED and
#      14 counter-checks that have to keep building -- in both compilers, with
#      the whole message compared character for character.
#  43. THE SECOND MACHINE (tools/aarch64/, round 80): the same Firn program
#      compiled for x86-64 AND for aarch64, both RUN, and the standard
#      output compared character for character (tools/aarch64/run.sh, in
#      both build stages). On top of that the object file itself:
#      EM_AARCH64 with an x86 counter-check, the four promised relocation
#      types, the disassembly, and the calling convention against
#      aarch64-linux-gnu-gcc in both directions past the end of the
#      register file (tools/aarch64/machine.sh). What aarch64 cannot do is
#      counted and named, not filtered out.
#  65. FREESTANDING TARGETS (tools/freestanding/none.sh, round
#      ARM-FREESTANDING): `--target=x86_64-none` and `--target=aarch64-none`
#      -- no operating system underneath. The x86 build has to stay OCTET
#      IDENTICAL to the plain `profile kernel` build, and both images have
#      to BOOT in QEMU and say something over the serial line.
#  66. The two system call tables (tools/aarch64/syscall_table.sh, round
#      ARM-FREESTANDING): `compiler/src/syscalls.rs` against
#      `lib/firnc1/syscalls.fi`, the latter read out of a running program
#      built by both compilers.
#  44. Checked integer arithmetic (tools/checked/run.sh, round 72): a
#      program that goes out of range ABORTS in dev/dev-fast/release-safe
#      and WRAPS in release-fast -- in BOTH compilers, with the same
#      message octet for octet (file, line, column, operator). Plus the
#      explicit `+% -% *%` / `+| -| *|`, which are never checked in any
#      level, and two counter-checks: what stays in range behaves exactly
#      as it always did, and a program without a checked operation carries
#      neither the message table nor the trampoline.
#  46. THE FOUR BUILD LEVELS AGREE (tools/optlevels/run.sh, round 90):
#      fourteen programs through BOTH compilers in all four levels, and
#      every level has to produce the same exit code and the same output --
#      the question that would have caught round 90's wrong-code bug
#      (`mul` writes rdx, the allocator did not know) on the day it was
#      merged. With three counter-checks: an overflowing program MUST
#      differ between release-fast and the checked levels, and the exact
#      crossing analysis has to agree with the coarse one
#      (`FIRN_RA_ROUGH=1`).
#  45. THE FIRST FIVE MINUTES (tools/firstrun/run.sh, round 88): eight
#      programs of the kind a stranger writes before he has read anything --
#      join text, compare, print, take pieces out, put a number into a
#      sentence, read a file, forty thousand joins as a real load on the
#      collector, and `string`/`str` as ONE type. Not one of them says a
#      word about a collector; each has to COMPILE, RUN and print exactly
#      its `.out` file, with the optimizer, without it, and through firnc1.
#      Four counter-checks: a program without text gets NO setup in
#      `_start`, the joining one gets it EXACTLY once, `profile kernel` gets
#      neither an entry point nor a collector, and both spellings of the
#      text type pull in the same runtime and name the same canonical type
#      in an error message.
#  53. THE TEST RUNNER AND THE LINE TABLE (round 94,
#      tools/testrunner/run.sh): `#[test]` functions found by the compiler,
#      run one process per case, reported as JSON and as TAP with name,
#      outcome, duration and file:line:column. Counter-checks: the case
#      after a crashing one is still in the report (without isolation it
#      would not be), a file without a test case is refused, a file with a
#      `main` of its own is refused, a wrong signature is refused, and the
#      same file is core language for BOTH compilers. Section 25
#      (tools/dwarf/run.sh) grew the second half of the round: the line
#      table is held against the panic message the program prints itself.
#  53b. THE SUITE RUNNER (tools/testrunner/suite.sh, roadmap r26): the
#      programs of tests/ in the four build levels as json, jsonl, junit or
#      text with name, status, duration and file:line:col -- checked on a tree
#      whose result is known case by case, with counter-checks.
#  53c. THE COMPILE CACHE (tools/cache/run.sh, roadmap r59, docs/CACHE.md): hit and
#      miss on import and flag changes, byte-identical to --no-cache, eight
#      parallel builds, damaged entries, size cap, assembled object cache.
#  53d. CODE COVERAGE (tools/coverage/run.sh, roadmap r982, docs/COVERAGE.md): lines and
#      functions of a run via callgrind and the line table -- exact uncovered lines
#      and hit counts, merge, build levels, #[test] programs, counter-checks.
#  10. DOM soak run (tools/dom_soak/run.sh): the DOM prototype in Firn builds
#      real cycles continuously (parent/child, listener, JS wrapper) and must
#      not grow while doing so; the deliberately leaking counter-check with
#      reference counts MUST strike, otherwise the measurement counts as broken.
#
# No '|| true', no swallowing of exit codes: set -euo pipefail.
set -euo pipefail

cd "$(dirname "$0")"
ROOT=$(pwd)
. "$ROOT/tools/brand.sh"
FIRNC="$ROOT/compiler/target/release/$BRAND_COMPILER"
WORK="${TEST_WORK:-$ROOT/.test-work}"

usage="usage: test.sh [--all] [--stage N]"
while [ "$#" -gt 0 ]; do
    case "$1" in
        --all) export TESTSKIP_ALL=1; shift ;;
        --stage) TEST_STAGE="${2:?$usage}"; shift 2 ;;
        *) echo "$usage" >&2; exit 2 ;;
    esac
done
if [ -n "${TEST_STAGE:-}" ] && [ -z "${TEST_STAGE_ACTIVE:-}" ]; then
    STAGE_SCRIPT=$(mktemp "$ROOT/.test-stage.XXXXXX")
    trap 'rm -f "$STAGE_SCRIPT"' EXIT
    trap 'exit 143' TERM INT
    bash tools/teststages/select.sh "$TEST_STAGE" > "$STAGE_SCRIPT"
    STAGE_RC=0
    TEST_STAGE_ACTIVE=1 TEST_WORK="$ROOT/.test-work-stage$TEST_STAGE" bash "$STAGE_SCRIPT" || STAGE_RC=$?
    exit "$STAGE_RC"
fi

# Module search path (round 39): `import std.*` resolves over $FIRNLIB to
# <repo>/lib -- no matter which directory a test project calls from.
export "$BRAND_SYSROOT_ENV=$ROOT/lib"
. "$ROOT/tools/testskip/hooks.sh"

PASS=0
FAIL=0
FAILED=""

ok()  { PASS=$((PASS + 1)); }
# Report lines of a section. No match is not a failure: a section skipped by testskip has no such
# lines, and under set -e with pipefail a bare grep would end the stage and its other sections.
show_lines() { grep "$@" || true; }
bad() { FAIL=$((FAIL + 1)); FAILED="$FAILED\n  $1"; echo "  FAIL  $1"; }
run_mc_part() {
    local part=$1
    if MC_PART="$part" MC_SHARD="${TEST_SHARD_INDEX:-0}/${TEST_SHARD_COUNT:-1}" bash tools/mc/run.sh > "$WORK/mc-$part.log" 2>&1; then
        ok
        show_lines -E '^(RESULT|mc tests)' "$WORK/mc-$part.log" | sed 's/^/ /'
    else
        bad "tools/mc/run.sh $part failed (see .test-work/mc-$part.log)"
        grep -E 'FAIL|RESULT' "$WORK/mc-$part.log" | head -10 | sed 's/^/   /' || true
    fi
}

echo "== 1. build the compiler =="
cargo build --release --manifest-path compiler/Cargo.toml

echo "== 1b. repository hygiene: gctext.fi fresh, no new duplicate test numbers (tools/hygiene/check.sh, r574) =="
if bash tools/hygiene/check.sh; then ok; else bad "tools/hygiene/check.sh"; fi

echo "== 1c. skipping is sound: after every kind of edit the affected test runs (tools/testskip/gate.sh, r1858) =="
if bash tools/testskip/gate.sh; then ok; else bad "tools/testskip/gate.sh"; fi

echo "== 2. module tests of the compiler =="
RUST_MIN_STACK=${RUST_MIN_STACK:-268435456} testskip_run cargo test --release --manifest-path compiler/Cargo.toml -- --test-threads=4 >/dev/null
echo "   cargo test: ok"

rm -rf "$WORK"
mkdir -p "$WORK"

. "$ROOT/tools/testcases/cases.sh"
. "$ROOT/tools/testcases/parallel_cases.sh"

echo "== 3. positive tests (in every build level) =="
PROGS=$(ls tests/*.fi tests/opt/*.fi examples/*.fi)
SHARD_INDEX=${TEST_SHARD_INDEX:-0}
SHARD_COUNT=${TEST_SHARD_COUNT:-1}
mapfile -t SHARD_PROGS < <(printf '%s\n' $PROGS | awk -v i="$SHARD_INDEX" -v n="$SHARD_COUNT" '(NR - 1) % n == i')
par_tally < <(printf '%s\n' "${SHARD_PROGS[@]}" | par_each positive_case_worker "$PAR_SERIAL_TABLE")
echo "   ${#SHARD_PROGS[@]} programs x 4 runs (release-fast / no-opt / dev-fast / release-safe)"

echo "== 4. negative tests (error messages) =="
par_tally < <(printf '%s\n' tests/neg/*.fi | par_each negative_case_worker)

echo "== 5. proof of the optimiser =="
bash test_opt.sh > "$WORK/opt.log" 2>&1 && OPTRC=0 || OPTRC=$?
if [ "$OPTRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/opt.log" | sed 's/^/   /' || true
else
    bad "test_opt.sh failed (see .test-work/opt.log)"
    tail -20 "$WORK/opt.log" | sed 's/^/   /' || true
fi

echo "== 6. proof of the result-location guarantee (SPEC.md 13.1) =="
bash tools/result_location/run.sh > "$WORK/result_location.log" 2>&1 && EORC=0 || EORC=$?
if [ "$EORC" -eq 0 ]; then
    ok
    tail -1 "$WORK/result_location.log" | sed 's/^/   /' || true
else
    bad "tools/result_location/run.sh failed (see .test-work/result_location.log)"
    tail -20 "$WORK/result_location.log" | sed 's/^/   /' || true
fi

echo "== 7. architecture: field access <-> memory location separated =="
bash tools/layers/run.sh > "$WORK/layers.log" 2>&1 && SCRC=0 || SCRC=$?
if [ "$SCRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/layers.log" | sed 's/^/   /' || true
else
    bad "tools/layers/run.sh failed (see .test-work/layers.log)"
    tail -20 "$WORK/layers.log" | sed 's/^/   /' || true
fi

echo "== 8. symbol naming scheme (DESIGN_GOALS 4) =="
bash tools/symbole/run.sh > "$WORK/symbols.log" 2>&1 && SYRC=0 || SYRC=$?
if [ "$SYRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/symbols.log" | sed 's/^/   /' || true
else
    bad "tools/symbole/run.sh failed (see .test-work/symbols.log)"
    tail -20 "$WORK/symbols.log" | sed 's/^/   /' || true
fi

echo "== 8b. atomic primitive: 'lock xadd' (tools/atomic/run.sh, ROUND 47) =="
bash tools/atomic/run.sh > "$WORK/atomic.log" 2>&1 && ATRC=0 || ATRC=$?
if [ "$ATRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/atomic.log" | sed 's/^/   /' || true
else
    bad "tools/atomic/run.sh failed (see .test-work/atomic.log)"
    tail -20 "$WORK/atomic.log" | sed 's/^/   /' || true
fi

echo "== 8b2. build time environment variables (tools/env/run.sh, ROUND FIRN-ENV) =="
# `__env_or`/`__env_has` in both compilers: default and set, the finished
# program without an environment (`env -i`), the allow list, the manifest,
# and the shape `kernel/marke.fi` in OrientOS would use.
bash tools/env/run.sh > "$WORK/env.log" 2>&1 && EVRC=0 || EVRC=$?
if [ "$EVRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/env.log" | sed 's/^/   /' || true
else
    bad "tools/env/run.sh failed (see .test-work/env.log)"
    tail -30 "$WORK/env.log" | sed 's/^/   /' || true
fi

echo "== 8b3. stdlib found without FIRNLIB (tools/sysroot/run.sh, r664) =="
# repository / installed / deeper layouts, --print-sysroot, $FIRNLIB wins; firnc1 too if built.
bash tools/sysroot/run.sh > "$WORK/sysroot.log" 2>&1 && SYSRC=0 || SYSRC=$?
if [ "$SYSRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/sysroot.log" | sed 's/^/   /' || true
else
    bad "tools/sysroot/run.sh failed (see .test-work/sysroot.log)"
    tail -20 "$WORK/sysroot.log" | sed 's/^/   /' || true
fi

echo "== 8c. bounds: static dispatch without an indirect call (ROUND 50) =="
# `fn f[T: I]` calls the interface method DIRECTLY -- proven on the emitted
# assembly and on the FIR, with `dyn I` as a counter-check, in both compilers.
BOUNDS_MEASURE=${BOUNDS_MEASURE:-0} bash tools/bounds/run.sh > "$WORK/bounds.log" 2>&1 && SKRC=0 || SKRC=$?
if [ "$SKRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/bounds.log" | sed 's/^/   /' || true
else
    bad "tools/bounds/run.sh failed (see .test-work/bounds.log)"
    tail -20 "$WORK/bounds.log" | sed 's/^/   /' || true
fi

echo "== 9. HTML5 tokenizer against html5lib (tools/tokenizer/run.sh) =="
bash tools/tokenizer/run.sh --fast > "$WORK/tokenizer.log" 2>&1 && TKRC=0 || TKRC=$?
if [ "$TKRC" -eq 0 ]; then
    ok
    grep -E '^TOTAL' "$WORK/tokenizer.log" | sed 's/^/   /' || true
else
    bad "tools/tokenizer/run.sh failed (see .test-work/tokenizer.log)"
    tail -20 "$WORK/tokenizer.log" | sed 's/^/   /' || true
fi

echo "== 9b. HTML tree construction + DOM core (tools/html/run.sh) =="
# The tree building in Firn (lib/browser/) against the own cases from the
# WHATWG standard, plus the real pages from testdata/realweb/ and the
# soak run with a counter-check. The short version; the full run is in
# docs/ROUND54.md.
bash tools/html/run.sh --fast > "$WORK/tree.log" 2>&1 && BMRC=0 || BMRC=$?
if [ "$BMRC" -eq 0 ]; then
    ok
    grep -E '^TOTAL|^OK:' "$WORK/tree.log" | sed 's/^/   /' || true
else
    bad "tools/html/run.sh failed (see .test-work/tree.log)"
    tail -20 "$WORK/tree.log" | sed 's/^/   /' || true
fi

echo "== 9c. CSS: syntax, selectors, cascade (tools/css/run.sh) =="
# The CSS path in Firn (lib/css/) against the foreign suite
# css-parsing-tests, against the own cases for cascade and error tolerance,
# against cssselect2 on the real pages, plus the soak run with a counter
# check. The short version; the full run is in docs/ROUND60.md.
CSS_SOAK_MS=${CSS_SOAK_MS:-6000} bash tools/css/run.sh --fast > "$WORK/css.log" 2>&1 && CSRC=0 || CSRC=$?
if [ "$CSRC" -eq 0 ]; then
    ok
    grep -E '^TOTAL|^OK:|^match comparisons' "$WORK/css.log" | sed 's/^/   /' || true
else
    bad "tools/css/run.sh failed (see .test-work/css.log)"
    tail -20 "$WORK/css.log" | sed 's/^/   /' || true
fi

echo "== 10. DOM soak run: cycles without a leak (tools/dom_soak/run.sh) =="
# The short version: 12 s per variant. The long run is in ACCEPTANCE.md item 2;
# the point here is that the promise is re-checked at EVERY change.
SOAK_SEC=${SOAK_SEC:-12} SOAK_CYCLES=${SOAK_CYCLES:-400000} \
  SOAK_SAMPLE=${SOAK_SAMPLE:-10000} SOAK_MIN_CYCLES=${SOAK_MIN_CYCLES:-100000} \
  bash tools/dom_soak/run.sh > "$WORK/dom_soak.log" 2>&1 && DSRC=0 || DSRC=$?
if [ "$DSRC" -eq 0 ]; then
    ok
    grep -E 'PASSED|counter-check strikes' "$WORK/dom_soak.log" | sed 's/^/   /' || true
else
    bad "tools/dom_soak/run.sh failed (see .test-work/dom_soak.log)"
    tail -20 "$WORK/dom_soak.log" | sed 's/^/   /' || true
fi

echo "== 11. lexer in Firn against the lexer in Rust (tools/lex_compare.sh) =="
# The first part of stage 1: `lib/firnc1/lexer.fi` produces the same
# token stream as `firnc0 --emit=tokens`, over the whole source corpus.
bash tools/lex_compare.sh > "$WORK/lex_compare.log" 2>&1 && LXRC=0 || LXRC=$?
if [ "$LXRC" -eq 0 ]; then
    ok
    grep -E '^(SAME|DIFFERENT|TOKENS|FLOATING)' "$WORK/lex_compare.log" | sed 's/^/   /' || true
else
    bad "tools/lex_compare.sh failed (see .test-work/lex_compare.log)"
    tail -20 "$WORK/lex_compare.log" | sed 's/^/   /' || true
fi

echo "== 28. the number reader: four readers, one bit pattern (tools/lexnum/run.sh, ROUND 65/71) =="
# ROUND 71: the same exercise for `f32`, with two references of its own --
# C `strtof` and an exact reference in Decimal/Fraction. It was this
# measurement that found the real error of the round: reading a decimal as a
# correctly rounded binary64 and narrowing it afterwards is NOT correctly
# rounded (63568 of 239064 middle cases came out one ulp wrong).
# The corpus of the project contains a few dozen floating point literals, all
# of them harmless. That is why the divergence at `9007199254740991.0` only
# came to light in round 63 -- BY ACCIDENT. Here several thousand literals
# that are MEANT to hurt are read by four readers: the lexer in Rust, the
# lexer in Firn, C `strtod` and Python. Compared is the bit pattern.
bash tools/lexnum/run.sh > "$WORK/lexnum.log" 2>&1 && LNRC=0 || LNRC=$?
if [ "$LNRC" -eq 0 ]; then
    ok
    grep -E '^   (float literals|integer literals|firnc0 vs|refused literals)|^OK:' "$WORK/lexnum.log" | sed 's/^/   /' || true
else
    bad "tools/lexnum/run.sh failed (see .test-work/lexnum.log)"
    tail -20 "$WORK/lexnum.log" | sed 's/^/   /' || true
fi

echo "== 31. str does not leak: endurance run with a counter-check (tools/strsoak/run.sh, ROUND 70) =="
# `a + b` on `str` allocates in the GC heap. The endurance run builds many
# short lived strings and measures the REAL memory of the process (RSS out of
# /proc/self/statm). The counter-check with the collection threshold set to
# infinity runs EVERY TIME -- if that one stays flat too, the measuring method
# is broken and the green result is worthless.
bash tools/strsoak/run.sh > "$WORK/strsoak.log" 2>&1 && SSRC=0 || SSRC=$?
if [ "$SSRC" -eq 0 ]; then
    ok
    grep -E '^  (firnc0|firnc1)|^STRSOAK' "$WORK/strsoak.log" | sed 's/^/   /' || true
else
    bad "tools/strsoak/run.sh failed (see .test-work/strsoak.log)"
    tail -20 "$WORK/strsoak.log" | sed 's/^/   /' || true
fi

echo "== 12. parser in Firn against the parser in Rust (tools/parser_compare.sh) =="
bash tools/parser_compare.sh > "$WORK/parser_compare.log" 2>&1 && PVRC=0 || PVRC=$?
if [ "$PVRC" -eq 0 ]; then
    ok
    grep -E '^(SAME|DIFFERENT|NOT CORE)' "$WORK/parser_compare.log" | sed 's/^/   /' || true
else
    bad "tools/parser_compare.sh failed (see .test-work/parser_compare.log)"
    tail -20 "$WORK/parser_compare.log" | sed 's/^/   /' || true
fi

echo "== 13. layout and ABI in Firn against Rust (tools/types_compare.sh) =="
bash tools/types_compare.sh > "$WORK/types_compare.log" 2>&1 && TVRC=0 || TVRC=$?
if [ "$TVRC" -eq 0 ]; then
    ok
    grep -E '^(SAME|DIFFERENT|WITH STRUCTS)' "$WORK/types_compare.log" | sed 's/^/   /' || true
else
    bad "tools/types_compare.sh failed (see .test-work/types_compare.log)"
    tail -20 "$WORK/types_compare.log" | sed 's/^/   /' || true
fi

echo "== 14. type checker in Firn against Rust (tools/sema_compare.sh) =="
bash tools/sema_compare.sh > "$WORK/sema_compare.log" 2>&1 && SVRC=0 || SVRC=$?
if [ "$SVRC" -eq 0 ]; then
    ok
    grep -E '^(SAME|DIFFERENT|EXPRESSIONS|NOT CORE)' "$WORK/sema_compare.log" | sed 's/^/   /' || true
else
    bad "tools/sema_compare.sh failed (see .test-work/sema_compare.log)"
    tail -20 "$WORK/sema_compare.log" | sed 's/^/   /' || true
fi

echo "== 15. lowering in Firn against Rust (tools/fir_compare.sh) =="
bash tools/fir_compare.sh > "$WORK/fir_compare.log" 2>&1 && FVRC=0 || FVRC=$?
if [ "$FVRC" -eq 0 ]; then
    ok
    grep -E '^(SAME|DIFFERENT|INSTRUCTIONS|DEFER)' "$WORK/fir_compare.log" | sed 's/^/   /' || true
else
    bad "tools/fir_compare.sh failed (see .test-work/fir_compare.log)"
    tail -20 "$WORK/fir_compare.log" | sed 's/^/   /' || true
fi

echo "== 16. the compiler in Firn compiles, the result runs (tools/self_compare.sh) =="
SELF_COMPARE_SHARD="${TEST_SHARD_INDEX:-0}/${TEST_SHARD_COUNT:-1}" bash tools/self_compare.sh > "$WORK/self_compare.log" 2>&1 && SBRC=0 || SBRC=$?
if [ "$SBRC" -eq 0 ]; then
    ok
    grep -E '^(SAME|DIFFERING|FAULTY|CODEGEN|ELAPSED)' "$WORK/self_compare.log" | sed 's/^/   /' || true
else
    bad "tools/self_compare.sh failed (see .test-work/self_compare.log)"
    tail -20 "$WORK/self_compare.log" | sed 's/^/   /' || true
fi

echo "== 17. the fixpoint: Firn compiles itself (tools/fixpoint.sh) =="
SELF_COMPARE_SHARD="${TEST_SHARD_INDEX:-0}/${TEST_SHARD_COUNT:-1}" bash tools/fixpoint.sh > "$WORK/fixpoint.log" 2>&1 && FPRC=0 || FPRC=$?
if [ "$FPRC" -eq 0 ]; then
    ok
    grep -E '^(STAGE|FIXPOINT|CORPUS)' "$WORK/fixpoint.log" | sed 's/^/   /' || true
else
    bad "tools/fixpoint.sh failed (see .test-work/fixpoint.log)"
    tail -20 "$WORK/fixpoint.log" | sed 's/^/   /' || true
fi

echo "== 20. concurrency: threads, mutex, atomic primitives (tools/thread/run.sh) =="
# Round 49. clone(2)/exit(2), `lock cmpxchg`, thread storage over `fs:0` --
# in three build stages and BOTH compilers, with counter-checks that have to
# strike. The soak run (tools/thread/stress.sh) does not run here but
# separately: it needs minutes.
bash tools/thread/run.sh > "$WORK/thread.log" 2>&1 && FDRC=0 || FDRC=$?
if [ "$FDRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/thread.log" | sed 's/^/   /' || true
else
    bad "tools/thread/run.sh failed (see .test-work/thread.log)"
    grep FAIL "$WORK/thread.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 19. freestanding: profile kernel, inline asm, MMIO, iretq (tools/freestanding/run.sh) =="
# Round 52. The kernel example is compiled by BOTH compilers into an
# ELF object file that has NO undefined name, contains no
# syscall and can be linked against a linker script.
bash tools/freestanding/run.sh > "$WORK/freestanding.log" 2>&1 && FSRC=0 || FSRC=$?
if [ "$FSRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/freestanding.log" | sed 's/^/   /' || true
else
    bad "tools/freestanding/run.sh failed (see .test-work/freestanding.log)"
    grep FAIL "$WORK/freestanding.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 9d. JavaScript: lexer, parser, interpreter (tools/js/run.sh) =="
# The JavaScript path in Firn (lib/js/) against the foreign suite test262
# (parser AND engine), against node on the same small programs, plus the
# endurance run with the deliberately leaking counter check.
JS_SOAK_ROUNDS=${JS_SOAK_ROUNDS:-20000} bash tools/js/run.sh --fast > "$WORK/js.log" 2>&1 && JSRC=0 || JSRC=$?
if [ "$JSRC" -eq 0 ]; then
    ok
    grep -E '^TOTAL|^OK:|^cross check' "$WORK/js.log" | sed 's/^/   /' || true
else
    bad "tools/js/run.sh failed (see .test-work/js.log)"
    tail -20 "$WORK/js.log" | sed 's/^/   /' || true
fi

echo "== 18. package and project system (tools/packages/run.sh) =="
# The manifest `firn.package`, the search order, visibility at module level and the
# build driver `--package` -- every case through BOTH compilers, messages
# compared octet for octet.
bash tools/packages/run.sh > "$WORK/packages.log" 2>&1 && PKRC=0 || PKRC=$?
if [ "$PKRC" -eq 0 ]; then
    ok
    grep -E '^PACKAGES' "$WORK/packages.log" | sed 's/^/   /' || true
else
    bad "tools/packages/run.sh failed (see .test-work/packages.log)"
    tail -20 "$WORK/packages.log" | sed 's/^/   /' || true
fi

echo "== 8d. functions as values: direct stays direct (tools/fnval/run.sh) =="
# Round 58. The function record costs nothing where no function value is
# used -- that is a claim about the emitted code, so it is measured on the
# emitted code, in both compilers and with counter-checks.
bash tools/fnval/run.sh > "$WORK/fnval.log" 2>&1 && FVRC=0 || FVRC=$?
if [ "$FVRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/fnval.log" | sed 's/^/   /' || true
else
    bad "tools/fnval/run.sh failed (see .test-work/fnval.log)"
    grep FAIL "$WORK/fnval.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 27. function values in a struct field (tools/fnfield/run.sh, ROUND 68) =="
# Round 68 (docs/ROUND68.md). `c.hook(a, b)` may now be written directly.
# What that costs is measured on the emitted code: exactly one `call rax`
# per field call, a direct call stays direct, a method of the same name
# wins and stays direct -- in both compilers and with counter-checks.
bash tools/fnfield/run.sh > "$WORK/fnfield.log" 2>&1 && FFRC=0 || FFRC=$?
if [ "$FFRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/fnfield.log" | sed 's/^/   /' || true
else
    bad "tools/fnfield/run.sh failed (see .test-work/fnfield.log)"
    grep FAIL "$WORK/fnfield.log" | head -10 | sed 's/^/   /' || true
fi
echo "== 23. layout: from the computed style to the box with coordinates (tools/layout/run.sh) =="
# Rounds 61 and 67. The box model with margin collapsing, the block flow,
# the inline flow with line boxes, floats and `clear`, position
# relative/absolute/fixed/sticky, the paint order with `z-index`, and the
# full flexbox of css-flexbox-1. THREE proofs, and none of them replaces
# another: the box tree against the frozen expectation (text against
# text), the SAME cases box against box out of getBoundingClientRect(),
# and the PAINT ORDER against document.elementFromPoint. Plus a soak run
# with a counter check.
#
# ROUND 78: the two browser comparisons run against the FROZEN measurement
# in tools/layout/reference/*.json -- Chromium was asked once, its answer
# is in the repository, and this section starts no foreign program and
# opens no socket. `bash tools/layout/run.sh --live-chromium` still asks a
# live browser, and `--refresh-reference` rewrites the frozen files; both
# are for a person at a keyboard and must never be called from here.
bash tools/layout/run.sh --fast > "$WORK/layout.log" 2>&1 && LYRC=0 || LYRC=$?
if [ "$LYRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/layout.log" | sed 's/^/   /' || true
else
    bad "tools/layout/run.sh failed (see .test-work/layout.log)"
    grep -E 'FAILED|ERROR' "$WORK/layout.log" | head -10 | sed 's/^/   /' || true
    tail -5 "$WORK/layout.log" | sed 's/^/   /' || true
fi

echo "== 21. english migration: no German identifiers left (tools/english/check.sh) =="
# Stage A (round 55): every identifier in compiler/src, lib, bin, tools,
# tests and demos is held against the morpheme table. A hit means
# that a German name was overlooked.
bash tools/english/check.sh > "$WORK/english.log" 2>&1 && ENRC=0 || ENRC=$?
if [ "$ENRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/english.log" | sed 's/^/   /' || true
else
    bad "tools/english/check.sh reports German identifiers (see .test-work/english.log)"
    tail -20 "$WORK/english.log" | sed 's/^/   /' || true
fi

echo "== 21b. english guard, shared (tools/english/no_german.py): German in code only goes down =="
# One guard for every repo (audit 07.10.2026): paths, identifiers, comments and string literals of all code files,
# frozen counts in no-german.baseline.json, allow list in no-german.json. The check above stays as the sharper one for Firn's own libs.
if { bash tools/english/no_german_selftest.sh && bash tools/english/no_german_ci.sh .; } > "$WORK/no_german.log" 2>&1; then
    ok
    tail -1 "$WORK/no_german.log" | sed 's/^/   /' || true
else
    bad "tools/english/no_german.py: more German than no-german.baseline.json allows (see .test-work/no_german.log)"
    tail -20 "$WORK/no_german.log" | sed 's/^/   /' || true
fi

echo "== 21c. the shared test kit (tools/testkit): ok/bad/check/summary for sh and py, PPM reader and compare =="
# One copy of ok()/bad() and of the PPM reader for all repos (audit 07.10.2026, ~240 + ~58 copies before).
if bash tools/testkit/selftest.sh > "$WORK/testkit.log" 2>&1; then
    ok
    tail -1 "$WORK/testkit.log" | sed 's/^/   /' || true
else
    bad "tools/testkit/selftest.sh failed (see .test-work/testkit.log)"
    tail -20 "$WORK/testkit.log" | sed 's/^/   /' || true
fi

if bash tools/testkit/parallel_test.sh > "$WORK/parallel.log" 2>&1; then
    ok
    tail -1 "$WORK/parallel.log" | sed 's/^/   /' || true
else
    bad "tools/testkit/parallel_test.sh failed (see .test-work/parallel.log)"
    grep FAIL "$WORK/parallel.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 21c2. pin tools: check_all + blobs.sh (tools/pin/check_all_test.sh); fleet state is reported, not gated =="
if bash tools/pin/check_all_test.sh > "$WORK/pin.log" 2>&1; then
    ok
    tail -1 "$WORK/pin.log" | sed 's/^/   /' || true
else
    bad "tools/pin/check_all_test.sh failed (see .test-work/pin.log)"
    tail -20 "$WORK/pin.log" | sed 's/^/   /' || true
fi
bash tools/pin/check_all.sh 2>&1 | grep -E '^(  FAIL|SUMMARY)' | sed 's/^/   fleet: /' || true

echo "== 21d. firn prune: keeps current, newest N, pinned versions (tools/toolchain/prune_test.sh) =="
if bash tools/toolchain/prune_test.sh > "$WORK/prune.log" 2>&1; then
    ok
    tail -1 "$WORK/prune.log" | sed 's/^/   /' || true
else
    bad "tools/toolchain/prune_test.sh failed (see .test-work/prune.log)"
    tail -20 "$WORK/prune.log" | sed 's/^/   /' || true
fi

echo "== 21e. binary size: only reachable code, panic texts once (tools/binsize/check.sh) =="
if bash tools/binsize/check.sh > "$WORK/binsize.log" 2>&1; then
    ok
else
    bad "tools/binsize/check.sh failed (see .test-work/binsize.log)"
fi
sed 's/^/   /' "$WORK/binsize.log" || true

echo "== 21f. ownership: every mode against off, cases and random programs (tools/ownership) =="
if bash tools/ownership/run.sh > "$WORK/ownership.log" 2>&1; then
    ok
else
    bad "tools/ownership/run.sh failed (see .test-work/ownership.log)"
fi
tail -5 "$WORK/ownership.log" | sed 's/^/   /' || true
if python3 -B tools/ownership/tree_fuzz.py --firnc "$FIRNC" --lib "$PWD/lib" --count 12 --out "$WORK/treefuzz" > "$WORK/treefuzz.log" 2>&1; then
    ok
else
    bad "tools/ownership/tree_fuzz.py found a difference (see .test-work/treefuzz.log)"
fi
tail -3 "$WORK/treefuzz.log" | sed 's/^/   /' || true

echo "== 24. the formatter: canonical shape (tools/fmt/run.sh, ROUND 64) =="
# firnfmt, written in Firn. Proven is: the token stream and the syntax tree
# stay unchanged over the WHOLE tree, a second run changes nothing, the
# shape does not depend on blanks (random test), and the tree in the
# repository IS in canonical shape. The short version; the full run is in
# docs/ROUND64.md.
bash tools/fmt/run.sh --fast > "$WORK/fmt.log" 2>&1 && FMRC=0 || FMRC=$?
if [ "$FMRC" -eq 0 ]; then
    ok
    grep -E '^   (files formatted|token stream|syntax tree|second run)' "$WORK/fmt.log" | sed 's/^/   /' || true
else
    bad "tools/fmt/run.sh failed (see .test-work/fmt.log)"
    grep FAIL "$WORK/fmt.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 25. debug information: gdb in a Firn program (tools/dwarf/run.sh, ROUND 64) =="
# `.debug_info` written by the compiler itself: functions, parameters, local
# variables with types. `gdb` is driven in batch mode and its output held
# against expectations -- breakpoint, backtrace, `info args`, `print` of a
# struct, of a pointer and of an array. With counter-checks: WITH the
# optimizer there must be no variable information.
bash tools/dwarf/run.sh > "$WORK/dwarf.log" 2>&1 && DWRC=0 || DWRC=$?
if [ "$DWRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/dwarf.log" | sed 's/^/   /' || true
else
    bad "tools/dwarf/run.sh failed (see .test-work/dwarf.log)"
    grep FAIL "$WORK/dwarf.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 26. the language server: firnc --lsp (tools/lsp/run.sh, ROUND 64) =="
# The Language Server Protocol over standard input/output, on the same
# lexer, parser and type checker the compiler uses. tools/lsp/client.py is
# a real client and holds the answers against expectations: diagnostics
# with the suggestions, definition, hover, completion, rename, formatting --
# with counter-checks.
bash tools/lsp/run.sh > "$WORK/lsp.log" 2>&1 && LSRC=0 || LSRC=$?
if [ "$LSRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/lsp.log" | sed 's/^/   /' || true
else
    bad "tools/lsp/run.sh failed (see .test-work/lsp.log)"
    grep FAIL "$WORK/lsp.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 29. the comfort layer: demo + input soak (tools/strlib/comfort/run.sh, ROUND 69) =="
# Two things, both with a counter-check: demos/number_check.fi really runs
# (four inputs, the whole output compared -- it reads from standard input
# and can therefore not lie in tests/), and the new input layer does not
# leak. The soak run reads lines with `io.read_line()` and releases every
# `Text`; RSS has to stay flat. The counter-check is the same program with
# the `free` left out -- its RSS HAS to climb, otherwise the measurement is
# broken. The short version; the long run is in docs/ROUND69.md.
COMFORT_LINES=${COMFORT_LINES:-60000} COMFORT_LEAK_LINES=${COMFORT_LEAK_LINES:-20000} \
  bash tools/strlib/comfort/run.sh > "$WORK/comfort.log" 2>&1 && CFRC=0 || CFRC=$?
if [ "$CFRC" -eq 0 ]; then
    ok
    grep -E '^   (demo|soak|counter-check)' "$WORK/comfort.log" | sed 's/^/   /' || true
else
    bad "tools/strlib/comfort/run.sh failed (see .test-work/comfort.log)"
    grep FAIL "$WORK/comfort.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 30. std.core in a kernel: the library without an allocator (tools/core/run.sh, ROUND 73) =="
# Round 52 forbade `import std.*` under `profile kernel` wholesale. Round 73
# makes the ban precise: the half of the library that needs neither an
# allocator nor a system call moved into lib/std/core.fi, and THAT module is
# admitted -- because it declares `profile kernel` itself and lands in the
# same compilation unit, where the claim gets checked.
# Proven here, with both compilers: demos/freestanding/kcore.fi says
# `import std.core`, becomes an ELF object WITHOUT an undefined name and
# WITHOUT a syscall instruction, boots in QEMU and reports over the serial
# line what it searched, split, read and allocated. With counter-checks:
# std.io/str/vec/rc stay refused, a module that CLAIMS the kernel profile
# and allocates all the same is refused, and the arena keeps RSS flat over
# 40 000 rounds while the leaking counter-check HAS to climb.
CORE_ROUNDS=${CORE_ROUNDS:-40000} CORE_LEAK_ROUNDS=${CORE_LEAK_ROUNDS:-20000} \
  bash tools/core/run.sh > "$WORK/core.log" 2>&1 && CORERC=0 || CORERC=$?
if [ "$CORERC" -eq 0 ]; then
    ok
    tail -1 "$WORK/core.log" | sed 's/^/   /' || true
    grep -E '^  OK    (soak|counter-check|firnc0: .core\.ok)' "$WORK/core.log" | sed 's/^/   /' || true
else
    bad "tools/core/run.sh failed (see .test-work/core.log)"
    grep FAIL "$WORK/core.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 32. the calling convention against GCC (tools/abi/run.sh, ROUND 71) =="
# Up to round 70 an `f64` travelled as a bit pattern in an INTEGER register.
# Within Firn that was consistent and correct; SPEC 14.1.f64 named it as
# deviation F2. With `f32` the debt came due: whoever reads a WAV or a glTF
# talks to code that somebody else translated, and that code follows System
# V AMD64.
# "We follow System V now" is a claim; this is the measurement. Firn objects
# are linked into a C program translated by GCC and called in BOTH
# directions -- GCC calls Firn, and Firn calls GCC (the stubs are weakened
# with `objcopy`, so the strong definitions of the C side win).
bash tools/abi/run.sh > "$WORK/abi.log" 2>&1 && ABIRC=0 || ABIRC=$?
if [ "$ABIRC" -eq 0 ]; then
    ok
    grep -E '^abi:|^RESULT' "$WORK/abi.log" | sed 's/^/   /' || true
else
    bad "tools/abi/run.sh failed (see .test-work/abi.log)"
    grep -E 'ERROR|FAIL' "$WORK/abi.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 33. f32 against real data: WAV and glTF (tools/f32data/run.sh, ROUND 71) =="
# A test in which a program writes a number and reads it back proves nothing
# about a file format -- it proves that the program agrees with itself.
# Here the octets come from outside: a WAV with 32-bit float PCM and a
# binary glTF, produced by tools/f32data/gen.py, read by BOTH compilers, and
# every value held against what Python reads out of the very same octets.
bash tools/f32data/run.sh > "$WORK/f32data.log" 2>&1 && F32RC=0 || F32RC=$?
if [ "$F32RC" -eq 0 ]; then
    ok
    grep -E 'identical|^OK' "$WORK/f32data.log" | sed 's/^/   /' || true
else
    bad "tools/f32data/run.sh failed (see .test-work/f32data.log)"
    grep -E 'DIFFERENT|FAIL' "$WORK/f32data.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 34. the features of round 66: generators, async, classes (tools/js/round66.sh) =="
# Section 9d measures the JavaScript path as a whole; this one measures the
# four groups of round 66 SEPARATELY, so that a regression in one of them
# cannot hide behind the total -- plus the endurance run that shows that a
# generator abandoned in the middle of its body, a promise and a BigInt are
# ordinary objects of the collector. Nothing is filtered.
bash tools/js/round66.sh --fast > "$WORK/round66.log" 2>&1 && R66RC=0 || R66RC=$?
if [ "$R66RC" -eq 0 ]; then
    ok
    grep -E '^   (generators|async|classes|gen |genleak|jobs )' "$WORK/round66.log" | sed 's/^/   /' || true
else
    bad "tools/js/round66.sh failed (see .test-work/round66.log)"
    grep -E 'FAILED|BELOW' "$WORK/round66.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 35. the features of round 74: built ins, regular expressions, dates (tools/js/round74.sh) =="
# Section 9d measures the JavaScript path as a whole, section 34 measures
# round 66; this one measures the groups of round 74 SEPARATELY. It holds
# the PATTERN ENGINE against node character for character -- test262 says
# whether a case passes, it does not say whether two engines agree on the
# captures a pattern produces, and that is exactly where a backtracking
# matcher goes wrong quietly. Plus the endurance run that shows that a
# compiled pattern, an iterator in mid-flight, a Date and the weak
# collections are ordinary objects of the collector. Nothing is filtered.
bash tools/js/round74.sh --fast > "$WORK/round74.log" 2>&1 && R74RC=0 || R74RC=$?
if [ "$R74RC" -eq 0 ]; then
    ok
    grep -E '^   (builtins|text|re_0|clean |leak )' "$WORK/round74.log" | sed 's/^/   /' || true
else
    bad "tools/js/round74.sh failed (see .test-work/round74.log)"
    grep -E 'FAILED|BELOW|DIFFERENT' "$WORK/round74.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 36. sockets against the outside: nc, curl, sixteen at once (tools/net/run.sh, ROUND 76) =="
# `tests/1600_net_echo.fi` in section 3 pushes 1 MiB between a server thread
# and a client IN THE SAME PROCESS. That is necessary and not enough: both
# ends are this repository, and two ends that misunderstand the same thing
# agree perfectly. Here the other end is somebody else's -- netcat is from
# 1996 and curl checks a status line, headers and Content-Length and says so
# when they are wrong. Plus the throughput as a NUMBER and the
# counter-checks: a port on which nothing listens has to refuse, and a
# server killed mid transfer must not leave its client hanging.
NET_MB=${NET_MB:-1} bash tools/net/run.sh > "$WORK/net.log" 2>&1 && NETRC=0 || NETRC=$?
if [ "$NETRC" -eq 0 ]; then
    ok
    grep -E '^  (release-fast|no-opt|dev-fast):' "$WORK/net.log" | sed 's/^/ /' || true
else
    bad "tools/net/run.sh failed (see .test-work/net.log)"
    grep -E 'FAIL|RESULT' "$WORK/net.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 37. NBT against Notch's reference file (tools/nbt/run.sh, ROUND 76) =="
# `bigtest.nbt` is the example of the NBT specification. `tools/nbt/bigtest.fi`
# rebuilds it out of `lib/std/nbt.fi`, and the first 1,543 octets have to be
# IDENTICAL to the published file -- not "parses the same", identical. That
# cannot be satisfied by a reader and a writer that are wrong in the same
# way. On top of it a second parser in Python turns the same files into the
# same canonical text, in BOTH directions, and the counter-checks (truncated,
# tag 13, negative length, 256 levels of nesting) all have to be refused.
bash tools/nbt/run.sh > "$WORK/nbt.log" 2>&1 && NBTRC=0 || NBTRC=$?
if [ "$NBTRC" -eq 0 ]; then
    ok
    grep -E '^  (reference|release-fast|no-opt|dev-fast)' "$WORK/nbt.log" | sed 's/^/ /' || true
else
    bad "tools/nbt/run.sh failed (see .test-work/nbt.log)"
    grep -E 'FAIL|RESULT' "$WORK/nbt.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 38. a Minecraft client gets into the world (tools/mcserver/run.sh, ROUND 76) =="
# `demos/mcserver` speaks protocol 765 (1.20.4) in offline mode. Three
# clients check it and none of them takes its word for anything:
# `tools/mcserver/harness.py` (own VarInt reader, own framing, own NBT
# parser -- and it logs into the VANILLA server too, so a failure here is
# this server's fault), the same harness with ONE OCTET PER WRITE, and
# node-minecraft-protocol, which validates every field against
# `minecraft-data` and throws when something does not fit. The UUID for
# 'Notch' has to be the one the real vanilla server derives.
# MC_FAST=1 runs only the optimised build stage.
MC_FAST=${MC_FAST:-0} bash tools/mcserver/run.sh > "$WORK/mcserver.log" 2>&1 && MCRC=0 || MCRC=$?
if [ "$MCRC" -eq 0 ]; then
    ok
    show_lines -E '^  [a-z-]+: +(ping: version|OK |the UUID|dribbled|nmp: login|OK nmp|flood:|play: chunk verified|config: Registry|SKIPPED|ping :|login:  *[0-9]|soak:|counter-check )' \
        "$WORK/mcserver.log" | sed 's/^/ /'
else
    bad "tools/mcserver/run.sh failed (see .test-work/mcserver.log)"
    grep -E 'FAIL|RESULT' "$WORK/mcserver.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 38b. Minecraft libraries, tests and cross-checks (tools/mc/run.sh, docs/MC-LIBS.md) =="
# Each part is spread over several stages (tools/teststages/stages.txt); run as one they take hours.
run_mc_part libs

echo "== 38c. Minecraft play runs against the real server (tools/mc/play/play.list, Xvfb, java, wine) =="
run_mc_part play

echo "== 39. foreign functions in both directions (tools/extfn/run.sh, ROUND 75) =="
# Round 75 built `extern fn` and a proof script for it, and then did not
# hang the proof into this suite -- so a later round could have broken the
# C ABI without anything going red. It is hung in here now. Six cases,
# both compilers (firnc0 and firnc1): Firn calls a C function
# (`callout`), Firn calls a symbol under a different name
# (`#[link_name]`), and C calls back into Firn through a function address
# it was handed (`#[export_c]` plus a callback).
bash tools/extfn/run.sh > "$WORK/extfn.log" 2>&1 && EXTRC=0 || EXTRC=$?
if [ "$EXTRC" -eq 0 ]; then
    ok
    grep -E '^(PASS|FAIL):? ' "$WORK/extfn.log" | sed 's/^/   /' || true
else
    bad "tools/extfn/run.sh failed (see .test-work/extfn.log)"
    grep -E 'FAIL' "$WORK/extfn.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 40. a pointer into a local cannot leave its frame (tools/escape/run.sh, ROUND 79) =="
# Round 66 found the gap while writing a JavaScript engine: a raw pointer into
# a LOCAL survived its frame and the compiler said nothing. Round 79 makes it
# an error at compile time -- in BOTH compilers, with the same text.
# 36 cases: 22 programs in which the address really gets out (return, an out
# parameter, a struct that is returned, a callee that keeps it, a thread) and
# 14 COUNTER-CHECKS -- correct programs with pointers that have to keep
# building. The counter-checks are the half that matters more: a checker that
# refuses everything catches every error. Every false alarm counts as a
# failure. The whole message block of firnc0 and firnc1 is compared with `cmp`.
bash tools/escape/run.sh > "$WORK/escape.log" 2>&1 && ESCRC=0 || ESCRC=$?
if [ "$ESCRC" -eq 0 ]; then
    ok
    grep -E '^  (cases|messages identical):|^PASS:' "$WORK/escape.log" | sed 's/^/ /' || true
else
    bad "tools/escape/run.sh failed (see .test-work/escape.log)"
    grep -E '^FAIL' "$WORK/escape.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 41. the standard library of round 81 (tools/stdlib81/run.sh) =="
# FOUR AREAS, none of them judged by this repository:
#   * HASH AND MAP: xxHash64 against the author's own implementation
#     (python-xxhash) and FNV-1a against its published vectors; then a
#     MILLION entries with string keys -- time, memory and the LONGEST
#     PROBE CHAIN, because open addressing degenerates silently. Plus an
#     endurance run (1.2 M insert+delete, RSS flat) WITH the counter-check
#     that leaves the deletions out and MUST grow.
#   * DEFLATE: everything Firn packs is unpacked by python3 zlib, by gzip
#     and by the gunzip binary, everything they pack is unpacked by Firn,
#     over empty input, one octet, incompressible data, one repeated octet
#     and real files -- plus four broken streams that have to be REFUSED.
#   * JSON: JSONTestSuite (testdata/json/) -- every y_ accepted, every n_
#     refused -- and the output against python3 -m json.tool.
#   * CRYPTO: 1,919 NIST CAVP vectors (testdata/crypto/), the FIPS 197
#     known answer test, multi block CBC/CFB8 against openssl (the KAT
#     files are single block and do not test chaining at all) and python3
#     hashlib/hmac over random data.
# All of it in THREE build stages. STDLIB81_FAST=1 runs the optimised one.
bash tools/stdlib81/run.sh > "$WORK/stdlib81.log" 2>&1 && STDRC=0 || STDRC=$?
if [ "$STDRC" -eq 0 ]; then
    ok
    show_lines -E '^  (FNV-1a|hash vectors|release-fast [0-9]|probe chain|soak |counter-check |level [0-9]|y_ |n_ |i_ |json.tool|json.load|error position|python/openssl|getrandom|testdata/|sha1 |sha256 |aes |cfb8 )' \
        "$WORK/stdlib81.log" | sed 's/^/ /'
    grep -E '^NIST TOTAL' "$WORK/stdlib81.log" | head -1 | sed 's/^/   /' || true
    grep -E '^  RESULT ok \(' "$WORK/stdlib81.log" | head -1 | sed 's/^/   deflate /' || true
else
    bad "tools/stdlib81/run.sh failed (see .test-work/stdlib81.log)"
    grep -E 'FAIL|RESULT' "$WORK/stdlib81.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 42. the speed of round 82 (tools/bench82/run.sh) =="
# THREE THINGS IN ONE SECTION, and the first one is not a measurement:
#
#   * BOTH PATHS, THE SAME ANSWER. `lib/std/crypto/accel.fi` is a SECOND
#     implementation of SHA-256 and AES-128, on the processor's own
#     instructions (`sha256rnds2`, `aesenc`). Every length from 0 to 300
#     octets goes through it AND through the scalar path, and the two have to
#     agree octet for octet -- plus the FIPS 197 and FIPS 180-4 known answers,
#     which come from outside this repository. That check runs BEFORE the
#     stopwatch, because a fast cipher that is wrong is worth less than a
#     slow one that is right.
#   * THE THROUGHPUT, against `openssl speed` and `gzip -6` ON THE SAME
#     MACHINE and, for DEFLATE, on literally the same octets. A number
#     without a yardstick next to it says nothing.
#   * THE REGRESSION LIMITS (`tools/bench82/minquota_*.txt`, and one CEILING
#     for the self compile). They sit at roughly half of what was measured:
#     this is a shared virtual machine and the same binary varies by a factor
#     of two depending on the neighbours. That catches a real regression and
#     not the noise.
#
# BENCH82_FULL=1 measures with bigger buffers; what runs here is the fast
# variant.
bash tools/bench82/run.sh > "$WORK/bench82.log" 2>&1 && B82RC=0 || B82RC=$?
if [ "$B82RC" -eq 0 ]; then
    ok
    show_lines -E '^  (SHA-256|AES-128-CBC|AES-CBC dec|AES-128-CFB8|DEFLATE|inflate|FIPS|processor|total:)' \
        "$WORK/bench82.log" | sed 's/^/ /'
else
    bad "tools/bench82/run.sh failed (see .test-work/bench82.log)"
    grep -E 'FAIL|MISMATCH|BELOW|ABOVE|RESULT' "$WORK/bench82.log" | head -12 | sed 's/^/   /' || true
fi
echo
echo "== 43. the second machine: aarch64 (tools/aarch64/, ROUND 80) =="
# Round 80 gave the compiler a second target. The proof is not that the
# code generator exists -- it is that the SAME source does the same thing on
# both machines. `run.sh` compiles every case of tests/*.fi twice, runs the
# x86-64 build natively and the aarch64 build under qemu-aarch64, and
# compares the standard output character for character and the exit code.
# Four buckets, all of them counted: SAME, DIFFERENT (the script fails if
# this is not 0), NOT SUPPORTED (the code generator REFUSED the program and
# said why) and ENVIRONMENT (the difference is the runner's -- and a C
# probe has to prove that in the same run, or the case counts as
# DIFFERENT again).
#
# `machine.sh` looks at the object file rather than at the behaviour:
# EM_AARCH64 with the x86 counter-check, R_AARCH64_CALL26 /
# ADR_PREL_PG_HI21 / ADD_ABS_LO12_NC / ABS64, the disassembly, and AAPCS64
# against aarch64-linux-gnu-gcc -- ten integer words and nine floating
# point words, so the stack part of the convention is exercised too.
#
# Without the cross toolchain both scripts say SKIP and the suite stays
# green. A64_FAST=1 runs only the optimised build stage.
A64_SHARD="${TEST_SHARD_INDEX:-0}/${TEST_SHARD_COUNT:-1}"
A64MRC=0
[ "${TEST_SHARD_INDEX:-0}" -ne 0 ] || bash tools/aarch64/machine.sh > "$WORK/a64_machine.log" 2>&1 || A64MRC=$?
if [ "$A64MRC" -eq 0 ]; then
    ok
    grep -sE '^(  ok |  aapcs64|SKIP)' "$WORK/a64_machine.log" | sed 's/^/ /' || true
else
    bad "tools/aarch64/machine.sh failed (see .test-work/a64_machine.log)"
    grep -E '^  FAIL' "$WORK/a64_machine.log" | head -10 | sed 's/^/   /' || true
fi

A64_RC=0
for stage in "" "--no-opt"; do
    [ -n "$stage" ] && [ "${A64_FAST:-0}" = "1" ] && continue
    tag=${stage:-opt}
    A64_SHARD=$A64_SHARD bash tools/aarch64/run.sh $stage > "$WORK/a64_run.$tag.log" 2>&1 && rc=0 || rc=$?
    if [ "$rc" -eq 0 ]; then
        ok
        show_lines -E '^(  (build stage|SAME|DIFFERENT|NOT SUPPORTED|ENVIRONMENT|x86 already|RESULT)|SKIP)' \
            "$WORK/a64_run.$tag.log" | sed 's/^/ /'
    else
        A64_RC=1
        bad "tools/aarch64/run.sh $stage failed (see .test-work/a64_run.$tag.log)"
        grep -E '^  DIFF |^FAIL' "$WORK/a64_run.$tag.log" | head -10 | sed 's/^/   /' || true
    fi
done

echo "== 65. FREESTANDING TARGETS: no operating system underneath (ROUND ARM-FREESTANDING) =="
# `--target=x86_64-none` and `--target=aarch64-none`. The two sharp claims
# are checked and not asserted:
#   * the x86 path does not change -- `--target=x86_64-none` and the plain
#     build of a `profile kernel` source produce the SAME OCTETS;
#   * both images BOOT. qemu-system-x86_64 -kernel and
#     qemu-system-aarch64 -M virt, and the serial output is compared.
# In between: the object file is ET_REL with no undefined name except the
# two the kernel author owes it, `syscall` and `profile app` are refused
# with a message that names the target, and `eret`/`mrs`/`msr` plus the
# interrupt register save are really in the machine code (round 80 could
# produce none of them).
bash tools/freestanding/none.sh > "$WORK/none.log" 2>&1 && NRC=0 || NRC=$?
if [ "$NRC" -eq 0 ]; then
    ok
    show_lines -E '^(FREESTANDING TARGETS|SKIP)' "$WORK/none.log" | sed 's/^/ /'
else
    bad "tools/freestanding/none.sh failed (see .test-work/none.log)"
    show_lines -E '^  FAIL' "$WORK/none.log" | head -10 | sed 's/^/   /'
fi

echo "== 66. the two system call tables agree (ROUND ARM-FREESTANDING) =="
# `compiler/src/syscalls.rs` (in use since round 80) and
# `lib/firnc1/syscalls.fi` (new, and without a caller until firnc1 can
# generate A64). The Firn one is read out of a RUNNING program built by both
# compilers, so a table that drifts is caught the day it drifts.
bash tools/aarch64/syscall_table.sh > "$WORK/systab.log" 2>&1 && SRC0=0 || SRC0=$?
if [ "$SRC0" -eq 0 ]; then
    ok
    show_lines -E '^(SYSCALL TABLES|  \(firnc1)' "$WORK/systab.log" | sed 's/^/ /'
else
    bad "tools/aarch64/syscall_table.sh failed (see .test-work/systab.log)"
    show_lines -E '^  FAIL' "$WORK/systab.log" | head -10 | sed 's/^/   /'
fi

echo "== 44. checked integer arithmetic (tools/checked/run.sh, ROUND 72) =="
# SPEC section 13, item L9. The number 44 and not 40: round 72 took 40 while
# it stood on an older `main`, and 40 to 43 were handed out in the meantime
# (40 = the escape analysis of round 79, 41 = the library of round 81,
# 42 = the speed of round 82, 43 = the second machine of round 80). Section
# numbers have collided in this project often enough that the next free one
# is worth checking with `grep -n 'echo "== ' test.sh` before it is used.
#
# What this measures cannot be seen anywhere else in the suite: section 3
# runs every test program in three build levels, but a program that PANICS
# is a failure there, never a result. Here the panic IS the result -- and
# the message it prints has to come out of BOTH compilers identically,
# which is the part that made the self-hosting fixpoint hold again.
bash tools/checked/run.sh > "$WORK/checked.log" 2>&1 && CHKRC=0 || CHKRC=$?
if [ "$CHKRC" -eq 0 ]; then
    ok
    grep -E '^(CHECKS|  compiler)' "$WORK/checked.log" | sed 's/^/   /' || true
else
    bad "tools/checked/run.sh failed (see .test-work/checked.log)"
    grep -E '  FAIL|CHECKS' "$WORK/checked.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 44b. the call stack of a panic (tools/panicstack/run.sh) =="
if bash tools/panicstack/run.sh > "$WORK/panicstack.log" 2>&1; then
    ok
else
    bad "tools/panicstack/run.sh failed (see .test-work/panicstack.log)"
    grep -E '  FAIL|^panicstack' "$WORK/panicstack.log" | head -12 | sed 's/^/   /' || true
fi
if bash tools/panicstack/size.sh > "$WORK/panicstack_size.log" 2>&1; then
    sed 's/^/   /' "$WORK/panicstack_size.log"
else
    bad "tools/panicstack/size.sh failed (see .test-work/panicstack_size.log)"
    sed 's/^/   /' "$WORK/panicstack_size.log"
fi

echo "== 44c. small programs: size of a window, separate debug file (tools/smallprog/run.sh) =="
if bash tools/smallprog/run.sh > "$WORK/smallprog.log" 2>&1; then
    ok
else
    bad "tools/smallprog/run.sh failed (see .test-work/smallprog.log)"
    grep -E '  FAIL|^smallprog' "$WORK/smallprog.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 45. the first five minutes with the language (tools/firstrun/run.sh, ROUND 88) =="
# Every other section here proves that something DIFFICULT works. This one
# proves that the EASY thing works: the programs anybody writes first. Round
# 87 failed four of the seven, for four different reasons -- the collector
# had to be started by hand, `str` reached only half of the methods of
# `Span`, `io.print_line("x")` took no argument, and the message that came
# out of it was German (docs/ROUND88.md).
bash tools/firstrun/run.sh > "$WORK/firstrun.log" 2>&1 && FRRC=0 || FRRC=$?
if [ "$FRRC" -eq 0 ]; then
    ok
    grep -E '^(PASS|  SKIP)' "$WORK/firstrun.log" | sed 's/^/   /' || true
else
    bad "tools/firstrun/run.sh failed (see .test-work/firstrun.log)"
    grep -E '^  FAIL|^FAIL' "$WORK/firstrun.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 46. global variables: 'static' and 'static mut' (tools/state/run.sh, ROUND 89) =="
# SPEC 14.1.statics. The one thing the kernel migration hung on: without a
# place that survives the function that wrote it there is no scheduler, no
# page allocator, no interrupt table and no device driver. What is measured
# here is not that a `static` compiles but WHERE it lands -- `readelf` says
# which section the linker really put it in -- that it is ONE place across
# module boundaries, that the kernel profile carries no undefined name of
# ours, and that both machines and both compilers agree.
bash tools/state/run.sh > "$WORK/state.log" 2>&1 && STRC=0 || STRC=$?
if [ "$STRC" -eq 0 ]; then
    ok
    grep -E '^state:|^   SKIPPED' "$WORK/state.log" | sed 's/^/   /' || true
else
    bad "tools/state/run.sh failed (see .test-work/state.log)"
    grep -E '^  FAIL|^state:' "$WORK/state.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 47. the checked index, the checked division, the panic handler (tools/checkidx/run.sh, ROUND 89) =="
# SPEC section 13, item L9 -- the same shape as section 44 and for the
# same reason: the ABORT is the result, and a program that panics counts as
# a failure in section 3, never as a measurement. On top of the message
# (which has to come out of both compilers octet for octet), this section
# measures what the promise COSTS: `release-fast` carries no comparison at
# all, and a loop the optimiser can prove is inside loses its check again.
bash tools/checkidx/run.sh > "$WORK/checkidx.log" 2>&1 && CIRC=0 || CIRC=$?
if [ "$CIRC" -eq 0 ]; then
    ok
    grep -E '^checkidx:' "$WORK/checkidx.log" | sed 's/^/   /' || true
else
    bad "tools/checkidx/run.sh failed (see .test-work/checkidx.log)"
    grep -E '^  FAIL|^checkidx:' "$WORK/checkidx.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 48. the four build levels agree (tools/optlevels/run.sh, ROUND 90) =="
bash tools/optlevels/run.sh > "$WORK/optlevels.log" 2>&1 && OLRC=0 || OLRC=$?
show_lines -E '^  (firnc0|firnc1|overflow|exact)' "$WORK/optlevels.log" | sed 's/^/ /'
if [ "$OLRC" -eq 0 ]; then
    ok
else
    bad "tools/optlevels/run.sh failed (see .test-work/optlevels.log)"
    sed 's/^/        /' "$WORK/optlevels.log" | grep FAIL | head -12 || true
fi
echo "== 51. the same package on two machines (tools/repro/two_machines.sh, ROUND 93) =="
# ACCEPTANCE item 5. Not "two directories" like `tools/repro/run.sh` of round
# 48, but a second run that differs in everything a second machine differs
# in: working directory, $HOME, $TMPDIR, $TZ, $LANG, $PATH, umask, the
# clock, the file time stamps, the ORDER the sources were written in, the
# path of the compiler binary -- and, if qemu-x86_64 is installed, the CPU
# implementation. Measured on BOTH compilers, plus the lock file.
bash tools/repro/two_machines.sh > "$WORK/twomachines.log" 2>&1 && TMRC=0 || TMRC=$?
show_lines -E '^   (sources|binary|assembly|firn\.lock|the program)' "$WORK/twomachines.log" \
    | cut -c1-110 | sed 's/^/ /'
if [ "$TMRC" -eq 0 ]; then
    ok
else
    bad "tools/repro/two_machines.sh failed (see .test-work/twomachines.log)"
    grep -E 'DIFFERENT|FAILED|MISSING|failed' "$WORK/twomachines.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 52. phi nodes: the loop counter leaves the frame (tools/phi/run.sh, ROUND 92) =="
bash tools/phi/run.sh > "$WORK/phi.log" 2>&1 && PHRC=0 || PHRC=$?
show_lines -E '^  (@sum_to|without the pass|sum_to|rotate|swap_n|frame|aarch64|four levels|firnc1)' "$WORK/phi.log" | sed 's/^/ /'
if [ "$PHRC" -eq 0 ]; then
    ok
else
    bad "tools/phi/run.sh failed (see .test-work/phi.log)"
    grep -E '^  FAIL|^phi:' "$WORK/phi.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 53. the test runner and the line table (ROUND 94) =="
# Two things of item 4 of ACCEPTANCE.md, both measured and not claimed:
#   * `firnc --test` finds `#[test]` functions, runs each of them in a
#     process of its own and reports JSON/TAP with name, outcome, duration
#     and file:line:column. A case that crashes does not take the runner
#     with it -- the case after it is in the report.
#   * the LINE TABLE agrees with the program's own panic message, at every
#     build level, even for a function the optimizer embedded in its caller.
#     Before this round an optimized build attributed everything to the line
#     of the `fn` (tools/dwarf/run.sh sections 7 and 8).
bash tools/testrunner/run.sh > "$WORK/testrunner.log" 2>&1 && TRRC=0 || TRRC=$?
if [ "$TRRC" -eq 0 ]; then
    ok
    grep -E '^   (case |total|the case after|firnc1|tools/testrunner)' "$WORK/testrunner.log" | head -8 | sed 's/^/   /' || true
    tail -1 "$WORK/testrunner.log" | sed 's/^/   /' || true
else
    bad "tools/testrunner/run.sh failed (see .test-work/testrunner.log)"
    grep FAIL "$WORK/testrunner.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 53b. the suite runner: json / jsonl / junit over a known tree (tools/testrunner/suite.sh, r26) =="
bash tools/testrunner/suite.sh > "$WORK/suite_runner.log" 2>&1 && SRRC=0 || SRRC=$?
if [ "$SRRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/suite_runner.log" | sed 's/^/   /' || true
else
    bad "tools/testrunner/suite.sh failed (see .test-work/suite_runner.log)"
    grep FAIL "$WORK/suite_runner.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 53c. the compile cache: hit, miss, byte-identical to uncached, concurrent (tools/cache/run.sh, r59) =="
bash tools/cache/run.sh > "$WORK/cache_proof.log" 2>&1 && CCRC=0 || CCRC=$?
if [ "$CCRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/cache_proof.log" | sed 's/^/   /' || true
else
    bad "tools/cache/run.sh failed (see .test-work/cache_proof.log)"
    grep FAIL "$WORK/cache_proof.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 53d. code coverage: lines and functions via callgrind and the line table (tools/coverage/run.sh, r982) =="
bash tools/coverage/run.sh > "$WORK/coverage.log" 2>&1 && COVRC=0 || COVRC=$?
if [ "$COVRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/coverage.log" | sed 's/^/   /' || true
else
    bad "tools/coverage/run.sh failed (see .test-work/coverage.log)"
    grep FAIL "$WORK/coverage.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 53e. the compile cache of firnc1: hit, miss, byte-identical to uncached, damaged entries, concurrent (tools/cache/run_c1.sh, r989) =="
bash tools/cache/run_c1.sh > "$WORK/cache_c1_proof.log" 2>&1 && CC1RC=0 || CC1RC=$?
if [ "$CC1RC" -eq 0 ]; then
    ok
    tail -1 "$WORK/cache_c1_proof.log" | sed 's/^/   /' || true
else
    bad "tools/cache/run_c1.sh failed (see .test-work/cache_c1_proof.log)"
    grep FAIL "$WORK/cache_c1_proof.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 53f. firnc check: warm equals cold equals build (tools/check/run.sh, r1857) =="
if bash tools/check/run.sh > "$WORK/check_cmd.log" 2>&1; then
    ok
else
    bad "tools/check/run.sh failed (see .test-work/check_cmd.log)"
    grep FAIL "$WORK/check_cmd.log" | head -10 | sed 's/^/   /' || true
fi

# ROUND K3. Sections 53 and 54 belong to the rounds running in parallel;
# this one was assigned 55 and takes it whether or not those land.
echo "== 55. a TCP/IP stack of its own, measured against Linux (tools/k3net/run.sh, ROUND K3) =="
bash tools/k3net/run.sh > "$WORK/k3net.log" 2>&1 && K3RC=0 || K3RC=$?
show_lines -E '^        (throughput|rtt|md5|retransmissions|out-of-order|sent |symbols|udp_back|body:)' "$WORK/k3net.log" | sed 's/^ */ /'
show_lines -E '^K3NET: ' "$WORK/k3net.log" | sed 's/^/ /'
if [ "$K3RC" -eq 0 ]; then
    ok
else
    bad "tools/k3net/run.sh failed (see .test-work/k3net.log)"
    grep -E '^  FAIL' "$WORK/k3net.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 54. the Unicode table out of the UCD and the endurance run of the collector (ROUND 95) =="
# ACCEPTANCE items 6 and 2.
#
# (a) tools/ucd/build.sh --verify: the build step reads UnicodeData.txt and
#     DerivedCoreProperties.txt (sha256 pinned), the COMPILER parses them in
#     `comptime` blocks, tools/ucd/pack.fi packs the result into the three
#     stage table -- and the outcome has to be octet for octet the file that
#     lies in the repository. That is what keeps round 93's reproducibility
#     intact: a generated file that is not reproducible would break it.
# (b) tools/ucd/probe_tables asks the table about every one of the 1,114,112
#     code points and tools/ucd/verify_tables.py holds the answers against a
#     parser of its own over both UCD files.
# (c) tools/gc_soak/run.sh: the endurance run with CHANGING object sizes,
#     with the counter-check that has to grow, plus the evaluation of the
#     long series and of the rescan A/B in tools/gc_soak/longrun/.
UCDRC=0
bash tools/ucd/build.sh --verify > "$WORK/ucd_build.log" 2>&1 || UCDRC=$?
show_lines -E '^   (the table at run time|level [123]|case mappings|identical|Unicode version|the generated source)' \
    "$WORK/ucd_build.log" | cut -c1-110 | sed 's/^/ /'
if [ "$UCDRC" -eq 0 ]; then
    FIRNLIB="$(pwd)/lib" compiler/target/release/firnc tools/ucd/probe_tables.fi \
        -o "$WORK/probe_tables" 2>> "$WORK/ucd_build.log" \
        && "$WORK/probe_tables" > "$WORK/ucd_answers.txt" \
        && python3 tools/ucd/verify_tables.py "$WORK/ucd_answers.txt" > "$WORK/ucd_verify.log" 2>&1 \
        || UCDRC=9
    grep -E 'IDENTICAL|DIFFERENT|compared' "$WORK/ucd_verify.log" | cut -c1-110 | sed 's/^/ /' || true
fi
SOAKRC=0
SOAK_SEC=${TEST_SOAK_SEC:-90} SOAK_LEAK_SEC=${TEST_SOAK_LEAK_SEC:-30} \
    SOAK_SAMPLE_MS=1000 SOAK_MIN_MS=1000000000 \
    bash tools/gc_soak/run.sh > "$WORK/gc_soak.log" 2>&1 || SOAKRC=$?
show_lines -E '^   (PASSED|FAILED|Counter-check|Overhead)|^     (duration|rounds|heap/live 2nd|pause per window|PASSED|FAILED)|^     throughput' \
    "$WORK/gc_soak.log" | cut -c1-110 | sed 's/^/ /'
GCCRC=0
bash tools/gc_certus/run.sh > "$WORK/gc_certus.log" 2>&1 || GCCRC=$?
bash tools/gc_meas/check.sh >> "$WORK/gc_certus.log" 2>&1 || GCCRC=$?
show_lines -E '^   (gc_certus|FAIL|COMPILE-FAIL)' "$WORK/gc_certus.log" | cut -c1-110 | sed 's/^/ /'
if [ "$UCDRC" -eq 0 ] && [ "$SOAKRC" -eq 0 ] && [ "$GCCRC" -eq 0 ]; then
    ok
else
    bad "round 95 failed (ucd $UCDRC, soak $SOAKRC, gc_certus $GCCRC -- see .test-work/ucd_build.log, .test-work/gc_soak.log, .test-work/gc_certus.log)"
    grep -E 'FAILED|ERROR|error' "$WORK/ucd_build.log" "$WORK/ucd_verify.log" "$WORK/gc_soak.log" 2>/dev/null | head -10 | sed 's/^/   /' || true
fi
echo "== 59. the official html5lib tests, the DOM and the style tree (tools/domb1/run.sh, ROUND B1) =="
# The number 59 is fixed for this round; 53 to 58 belong to the rounds that
# were running next to it.
bash tools/domb1/run.sh > "$WORK/domb1.log" 2>&1 && B1RC=0 || B1RC=$?
show_lines -E '^   (tree construction|DOM and style)|^B1: ' "$WORK/domb1.log" | sed 's/^/ /'
if [ "$B1RC" -eq 0 ]; then
    ok
else
    bad "tools/domb1/run.sh failed (see .test-work/domb1.log)"
    grep -E '^   (ERROR|FAILED)|^ *>>' "$WORK/domb1.log" | head -12 | sed 's/^/   /' || true
fi
echo "== 61. LAYOUT against the official Web Platform Tests (tools/layoutb2/run.sh, ROUND B2) =="
# The number 61 is fixed for this round; 60 belongs to round R96, which was
# running next to it.
#
# Round B1 made a tree with a computed style on every element. This round
# turns that into a tree of RECTANGLES -- and measures it against a suite
# nobody here wrote. The css/ area of the Web Platform Tests is mostly
# reftests, which need a rasteriser this round does not have; but a large
# part of it is SELF-DESCRIBING through `resources/check-layout-th.js`:
# the expected `offsetWidth`, `offsetLeft`, `clientHeight` and their kin
# stand in the markup as `data-expected-*` attributes. That is position
# and size instead of pixels, which is exactly what a layout engine
# produces. 471 such tests lie in tests/data/wpt-css (PROVENANCE.md there);
# the corpus, the three groups counted separately and the method are in
# docs/ROUNDB2.md.
#
# The section also proves the SPLIT that a browser lives on: laying the
# same tree out at 800, then at 400, then at 800 again has to give the
# first layout back, box for box, for every one of the 471 documents.
# Only the intrinsic widths survive a reflow -- they are the one thing the
# window width cannot change.
bash tools/layoutb2/run.sh > "$WORK/layoutb2.log" 2>&1 && B2RC=0 || B2RC=$?
show_lines -E '^   (b2|vertical|grid|script|all but script|corpus B2|reflow) ' \
    "$WORK/layoutb2.log" | sed 's/^/ /'
show_lines -E '^REFLOW: |^B2 OK: ' "$WORK/layoutb2.log" | sed 's/^/ /'
if [ "$B2RC" -eq 0 ]; then
    ok
else
    bad "tools/layoutb2/run.sh failed (see .test-work/layoutb2.log)"
    grep -E 'FAILED|Traceback|Error' "$WORK/layoutb2.log" | head -12 | sed 's/^/   /' || true
    tail -5 "$WORK/layoutb2.log" | sed 's/^/   /' || true
fi

echo "== 62. PAINTING against the official reference tests (tools/paintb3/run.sh, ROUND B3) =="
# The number 62 is fixed for this round; 60 belongs to round R96 and 61 to
# round B2, both of which were running next to it.
#
# Round B2 turned the tree of styles into a tree of RECTANGLES and could
# say where every box stands. It still had no picture, and it said so:
# most of the css/ area of the Web Platform Tests are REFERENCE TESTS,
# two documents that are rendered and whose PIXELS are compared, and
# nothing but a rasteriser can run them. This round is that rasteriser.
#
# What runs here: a display list in the order of CSS 2.1, Appendix E; a
# scanline rasteriser with exact, analytic anti-aliasing; round corners,
# eight border styles, linear and radial gradients, box and text shadows
# with a real blur, transparency, the separable blend modes and clipping;
# a TrueType reader with composite glyphs and kerning, whose advance
# widths flow BACK into the layout so that the line breaks where the
# letters end; and PNG in both directions. 541 reference pairs lie in
# tests/data/wpt-ref (PROVENANCE.md there), the method and the numbers are
# in docs/ROUNDB3.md.
#
# THE GUARD, and it is the point of the section: an engine that draws
# NOTHING passes every reference test in the world -- both sides come out
# white and white equals white. So a pair counts only if the picture is
# also not empty, the empty matches are printed separately as `vacuous`,
# and every own case carries the number of pixels its glyphs really set.
# That is the lesson of round K7B in the kernel, where a screen was 87 per
# cent correct and every single letter was missing.
bash tools/paintb3/run.sh > "$WORK/paintb3.log" 2>&1 && B3RC=0 || B3RC=$?
show_lines -E '^   (font |metrics |glyphs drawn|encoder |decoder |corpus |passed |vacuous |failed |reference tests|glyphs: |time/page|1\. ink|2\. shrink|the same with)' \
    "$WORK/paintb3.log" | sed 's/^/ /'
show_lines -E '^(B3 OK|CASES|PNG|TEXTFIT): ' "$WORK/paintb3.log" | sed 's/^/ /'
if [ "$B3RC" -eq 0 ]; then
    ok
else
    bad "tools/paintb3/run.sh failed (see .test-work/paintb3.log)"
    grep -E 'FAILED|Traceback|Error' "$WORK/paintb3.log" | head -12 | sed 's/^/   /' || true
    tail -5 "$WORK/paintb3.log" | sed 's/^/   /' || true
fi

echo "== 63. THE PAGE COMES ALIVE: scripts, invalidation and HTTP (ROUND B4) =="
# The number 63 is fixed for this round. 62 belongs to round B3.
#
# What rounds B1 to B3 built was a pipeline that ran ONCE: markup in,
# picture out. Two things were missing, and they are the two things that
# make a page a page: a script could not touch the tree, and nothing could
# fetch a document out of the network. This round is both.
#
# What runs here: the DOM as JavaScript sees it (`document`,
# `getElementById`, `querySelector`, `createElement`, `appendChild`,
# `textContent`, `innerHTML` through the FRAGMENT PARSING ALGORITHM,
# `setAttribute`, `classList`, `style`, `addEventListener` with the three
# phases of the event flow, `window`, `location`, `setTimeout`); the
# ordering of `<script>`, `<script async>` and `<script defer>`, with the
# external ones really fetched over a socket; a per-node DIRTY MARK that
# narrows the recomputation after a change; and an HTTP/1.1 client in Firn
# with chunked transfer, gzip, redirects, a cache and cookies.
#
# THE GUARDS, and they are the point of the section:
#   * the official `testharness.js` is used UNMODIFIED, and a file counts
#     only if its harness really finished AND produced at least one
#     subtest. A test that reports nothing passes nothing -- that is the
#     lesson of the 32 empty reference pictures of round B3, and the files
#     that could not run are printed as their own number.
#   * the narrowed recomputation is checked against a FULL layout after
#     EVERY single mutation, box for box, x, y, w and h as bit patterns.
#     A narrowing that is fast and wrong is worth less than none. It found
#     two real bugs while it was being built (docs/ROUNDB4.md 4.3).
#   * the HTTP client talks to Python's own `http.server`, started and
#     killed by the runner. Both ends being this repository is exactly the
#     situation in which a shared misunderstanding stays invisible.
#   * `https://` is REFUSED, by name, twice -- typed in and reached
#     through a redirect. TLS is not in this round and is not faked.
bash tools/liveb4/run.sh > "$WORK/liveb4.log" 2>&1 && B4RC=0 || B4RC=$?
show_lines -E '^   (url |http dates|Set-Cookie|Cookie header|http rules|persistent|jar / cache|keep-alive|script order|counter-check|own cases|document:|elements styled|nodes visited|boxes laid|microseconds|layout walls|boxes whose|files |subtests|wpt_|own_|http_|narrow_|layout after)' \
    "$WORK/liveb4.log" | sed 's/^/ /'
show_lines -E '^(B4 OK|B4-WPT|URL OK|COOKIE OK|HTTP OK|SCRIPTS OK|CASES OK|INVALIDATE OK): ' \
    "$WORK/liveb4.log" | sed 's/^/ /'
if [ "$B4RC" -eq 0 ]; then
    ok
else
    bad "tools/liveb4/run.sh failed (see .test-work/liveb4.log)"
    grep -E 'FAIL|Traceback|Error' "$WORK/liveb4.log" | head -12 | sed 's/^/   /' || true
    tail -5 "$WORK/liveb4.log" | sed 's/^/   /' || true
fi

echo "== 64. the promotion pass under stress (tools/promote/run.sh, round OPT-GENERAL) =="
# `promote` rotates only the loops that pay off; this runs a set of programs
# in both release levels normally and in the stress mode that rotates every
# loop.
bash tools/promote/run.sh > "$WORK/promote.log" 2>&1 && PRRC=0 || PRRC=$?
grep -E '^   promote \(normal' "$WORK/promote.log" || true
if [ "$PRRC" -eq 0 ]; then
    ok
else
    bad "tools/promote/run.sh failed (see .test-work/promote.log)"
    grep -E 'FAIL' "$WORK/promote.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 65. the libraries OpenPlan asked for, against other implementations (tools/libmvp/run.sh, LIB-001..010) =="
# std.fs and std.time, lib/zip and lib/pdf have their own positive tests
# (tests/1910..1913, in every build level above). This section holds them
# against programs nobody here wrote: Python's datetime/zoneinfo for 100,000
# UTC offsets, Python's zipfile and Info-ZIP both ways plus hostile
# archives, and poppler/pypdf for text, fonts, links, bookmarks, layers and
# the rendered pixels of a PDF.
bash tools/libmvp/run.sh > "$WORK/libmvp.log" 2>&1 && LMRC=0 || LMRC=$?
show_lines -E '^(time|zip|pdf|regex|i18n|jpeg|png|webp|gif|fuzz|print|clipboard|twowin):|^LIBMVP' "$WORK/libmvp.log" | sed 's/^/ /'
if [ "$LMRC" -eq 0 ]; then
    ok
else
    bad "tools/libmvp/run.sh failed (see .test-work/libmvp.log)"
    grep -E 'FAIL|DIFF' "$WORK/libmvp.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 66. TLS 1.3 client AND server, ECDSA signing (tools/tls/run.sh, round NET-REMOTE) =="
# Against Python's cryptography, openssl s_server/s_client, curl and
# Python's ssl -- with the refusals counted as counter-checks.
bash tools/tls/run.sh > "$WORK/tls.log" 2>&1 && TLSRC=0 || TLSRC=$?
show_lines -E '^(CRYPTO|CERT|TLS|P256|TLS SERVER) ' "$WORK/tls.log" | sed 's/^/   /'
if [ "$TLSRC" -eq 0 ]; then
    ok
else
    bad "tools/tls/run.sh failed (see .test-work/tls.log)"
    grep -E 'FAIL' "$WORK/tls.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 67. HTTP/1.1 server, WebSocket (Autobahn), SSE, pairing (tools/http/run.sh, round NET-REMOTE) =="
bash tools/http/run.sh > "$WORK/http.log" 2>&1 && HTRC=0 || HTRC=$?
show_lines -E '^(HTTP|WS CLIENT|AUTOBAHN) |Autobahn' "$WORK/http.log" | sed 's/^/   /'
if [ "$HTRC" -eq 0 ]; then
    ok
else
    bad "tools/http/run.sh failed (see .test-work/http.log)"
    grep -E 'FAIL' "$WORK/http.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 68. input (uinput in a VM with the real kernel) and examples/phone_remote end to end (round NET-REMOTE) =="
bash tools/input/run.sh > "$WORK/input.log" 2>&1 && INRC=0 || INRC=$?
show_lines -E '^(INPUT|SKIP)|events compared' "$WORK/input.log" | sed 's/^/   /'
bash tools/phone_remote/run.sh > "$WORK/phone_remote.log" 2>&1 && PRRC2=0 || PRRC2=$?
show_lines -E 'PHONE REMOTE|SKIP|builds' "$WORK/phone_remote.log" | sed 's/^/   /'
if [ "$INRC" -eq 0 ] && [ "$PRRC2" -eq 0 ]; then
    ok
else
    bad "tools/input/run.sh or tools/phone_remote/run.sh failed (see .test-work/input.log, phone_remote.log)"
    grep -E 'FAIL' "$WORK/input.log" "$WORK/phone_remote.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 69. WINDOWS: the same programs on two operating systems (x86_64-windows, under Wine) =="
# machine.sh  what the FILE is: PE32+, our own import table, the Win64
#             thunks, the stack probe, no `syscall` instruction left.
# run.sh      what the program DOES: every case of tests/ built for both
#             systems and compared; differences grouped by cause
#             (tools/windows/causes.txt), floor tools/windows/minquota.txt.
# net.sh      a TCP client over ws2_32.dll against a fixed-reply server.
# input/win.sh      lib/input over SendInput, the pointer read back.
# phone_remote/win.sh  examples/phone_remote as a .exe: pairing, refusals,
#             and the X server sees the pointer move.
#             coff.sh: `-c` objects without `as`, linked, against the direct image.
# All of them SKIP (exit 0) without mingw binutils / Wine / Xvfb.
WINRC=0
# Many programs at once: one after the other (6 at a time) this section took 90 minutes.
export WIN_JOBS=${WIN_JOBS:-16}
for t in tools/windows/machine.sh tools/windows/coff.sh tools/windows/net.sh tools/windows/run.sh tools/windows/wincred.sh tools/windows/updproc.sh tools/input/win.sh tools/phone_remote/win.sh; do
    lg="$WORK/win_$(basename "$(dirname "$t")")_$(basename "$t" .sh).log"
    bash "$t" > "$lg" 2>&1 || WINRC=1
    grep -E '^  (passed|SKIP|RESULT)|^(SKIP|INPUT-WIN)' "$lg" | sed 's/^/   /' || true
done
if [ "$WINRC" -eq 0 ]; then
    ok
else
    bad "the windows target failed (see .test-work/win_*.log)"
    grep -hE 'FAIL' "$WORK"/win_*.log | head -12 | sed 's/^/   /' || true
fi

echo "== 70. web.dom: the page's DOM from Firn in a real browser (lib/web/dom.fi + dom.js) =="
# examples/dom built for wasm32-browser, driven in headless Chromium: nodes
# created, real clicks reach the Firn handler, text never parsed as HTML,
# 5000 list items, no page errors. SKIPs (exit 0) without Playwright.
DOMRC=0
for o in --no-opt --opt-level=release-fast; do
    OPT="$o" bash tools/web/run.sh > "$WORK/web_dom.log" 2>&1 || DOMRC=1
    grep -E '^(dom:|SKIP)' "$WORK/web_dom.log" | sed "s/^/   $o /" || true
    [ "$DOMRC" -eq 0 ] || break
done
if [ "$DOMRC" -eq 0 ]; then
    ok
else
    bad "tools/web/run.sh failed (see .test-work/web_dom.log)"
    grep -E 'FAIL' "$WORK/web_dom.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 71. the move checker and drop in BOTH compilers (tools/moves/run.sh, round OWN-3, r192) =="
# compiler/src/moves.rs against lib/firnc1/moves.fi: every refused program is
# refused by both with the same message (the marker width aside), every
# accepted program with a `drop` builds in both and behaves the same.
bash tools/moves/run.sh > "$WORK/moves.log" 2>&1 && MVRC=0 || MVRC=$?
if [ "$MVRC" -eq 0 ]; then
    ok
    grep -E '^  (cases|messages identical)' "$WORK/moves.log" | sed 's/^/ /' || true
else
    bad "tools/moves/run.sh failed (see .test-work/moves.log)"
    grep -E '^FAIL' "$WORK/moves.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 72. the MP3 decoder in Firn: bit-exact against recorded checksums (tools/ton_build.sh, round TON) =="
# lib/ton/mp3.fi decodes four streams (stereo 44.1 kHz, mono 24 kHz, mono 8 kHz,
# short blocks); the PCM checksum has to equal the one recorded from a run
# against minimp3 (C). No foreign tool needed.
bash tools/ton_build.sh > "$WORK/ton.log" 2>&1 && TNRC=0 || TNRC=$?
if [ "$TNRC" -eq 0 ]; then
    ok
    grep -E 'PASS' "$WORK/ton.log" | sed 's/^/   /' || true
else
    bad "tools/ton_build.sh failed (see .test-work/ton.log)"
    tail -n 8 "$WORK/ton.log" | sed 's/^/   /' || true
fi

echo "== 73. manifest-lint: the ACTIONS manifests of the Fleitec family (tools/manifest-lint/run.sh, audit item 6) =="
# One format (`manifest 1`) read by OpenPlan, LogicLab, the OrientOS action bus and now FirnChat, FreeViewer, Daidalos.
# The linter takes the intersection of the three parsers; its tests break every rule once, and the fixtures are
# copies of the real manifests, which must pass. The projects run manifest_lint.py on their own ACTIONS in their CI.
bash tools/manifest-lint/run.sh > "$WORK/manifest-lint.log" 2>&1 && MLRC=0 || MLRC=$?
if [ "$MLRC" -eq 0 ]; then
    ok
    tail -n 2 "$WORK/manifest-lint.log" | sed 's/^/   /' || true
else
    bad "tools/manifest-lint/run.sh failed (see .test-work/manifest-lint.log)"
    tail -n 8 "$WORK/manifest-lint.log" | sed 's/^/   /' || true
fi

echo "== 74. archives, file hashes and the keyring against other implementations (tools/stdarchive/run.sh) =="
# std.tar, std.extract, std.safefs, std.hashfile and std.secret have their own positive tests (tests/2070..2073, in
# every build level above). This section holds them against programs nobody here wrote: GNU tar and Python's
# tarfile in both directions, fourteen hostile archives that must be refused whole, Info-ZIP and zipfile, hashlib,
# and Python's `cryptography` + PyNaCl for the encrypted vault (docs/STD_ARCHIVES.md).
bash tools/stdarchive/run.sh > "$WORK/stdarchive.log" 2>&1 && SARC=0 || SARC=$?
if [ "$SARC" -eq 0 ]; then
    ok
    tail -n 1 "$WORK/stdarchive.log" | sed 's/^/   /' || true
else
    bad "tools/stdarchive/run.sh failed (see .test-work/stdarchive.log)"
    grep -E 'FAIL|Traceback|Error' "$WORK/stdarchive.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 75. DNS resolver and https by name (tools/dns/run.sh, round DNS) =="
# lib/net/dns.fi against a fake DNS server in Python (what the server saw is
# counted from its log), against the real network when there is one, https by
# name against a hermetic Python TLS server (counter-checks: no roots, other
# name, other CA) and against piston-meta.mojang.com / api.modrinth.com; then
# the Windows build under Wine. tests/2090 and tests/2091 are in section 3.
bash tools/dns/run.sh > "$WORK/dns.log" 2>&1 && DNRC=0 || DNRC=$?
show_lines -E '^DNS |SKIP' "$WORK/dns.log" | sed 's/^/   /'
if [ "$DNRC" -eq 0 ]; then
    ok
else
    bad "tools/dns/run.sh failed (see .test-work/dns.log)"
    grep -E 'FAIL' "$WORK/dns.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 75b. authoritative DNS server (tools/dnsd/run.sh, lib/net/dnsd*.fi) =="
# tests/5070 (wire format) and tests/5071 (real sockets) are in section 3. Here: the finished
# program in three build stages, raw UDP/TCP octets decoded by check.py and by dig.
if bash tools/dnsd/run.sh > "$WORK/dnsd.log" 2>&1; then
    show_lines -E '^DNSD ' "$WORK/dnsd.log" | head -1 | sed 's/^/   /'
    ok
else
    bad "tools/dnsd/run.sh failed (see .test-work/dnsd.log)"
    grep -E 'FAIL' "$WORK/dnsd.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 76. appkit: the platform files agree, and the update runs end to end against a local store (tools/appkit/, lib/appkit) =="
# lib/appkit's unit tests are in tests/2050-2056 (section 3). Here: (1) the five platform files
# (Linux, Windows, Android, macOS, OrientOS) export the same names with the same signatures and
# type-check; (2) tools/appkit/e2e.sh -- the real orientstore tool publishes into a temp directory,
# a local server serves it, a program built on lib/appkit updates itself: check in all three
# modes, hash / signature / catalog / key / expiry / rollback attacks refused, channels, the floor,
# chunked / redirected / dropped / slow downloads, a cancelled download, the real replacement of
# the running program, and the rollback when the new version crashes or hangs; and tools/appkit/
# newapp_test.sh -- tools/newapp.sh makes a project that builds, starts on Xvfb and releases (needs
# lib/fui/kit.fi; it builds the Android APK too when the Android build tools are there). The Windows
# build under Wine runs the same script with APPKIT_E2E_WINDOWS=1 (about ten minutes); the Android
# update on the emulator (tools/appkit/android_check.sh: PackageInstaller, the system's question, a
# foreign key refused) with APPKIT_E2E_ANDROID=1 (it starts the AVD "firn" when no device is up).
# SKIPs (exit 0) without the orientstore tool or python3 cryptography.
python3 tools/appkit/platforms.py > "$WORK/appkit_platforms.log" 2>&1 && AKRC=0 || AKRC=$?
bash tools/appkit/e2e.sh > "$WORK/appkit_e2e.log" 2>&1 || AKRC=1
bash tools/appkit/newapp_test.sh > "$WORK/appkit_newapp.log" 2>&1 || AKRC=1
# the kit for another machine (tools/appkit/winkit.sh): built for Linux and run here
( kitdir=$(mktemp -d "${TMPDIR:-/tmp}/appkit-kit.XXXXXX") && trap 'rm -rf "$kitdir"' EXIT \
  && APPKIT_KIT_PORT=$(python3 -c "import socket;s=socket.socket();s.bind(('127.0.0.1',0));print(s.getsockname()[1])") bash tools/appkit/winkit.sh linux "$kitdir/kit.zip" \
  && python3 -c "import sys,zipfile;zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])" "$kitdir/kit.zip" "$kitdir" \
  && python3 "$kitdir/appkit-kit/run.py" ) > "$WORK/appkit_kit.log" 2>&1 || AKRC=1
if [ "${APPKIT_E2E_WINDOWS:-0}" = "1" ]; then
    E2E_TARGET=windows bash tools/appkit/e2e.sh > "$WORK/appkit_e2e_win.log" 2>&1 || AKRC=1
fi
if [ "${APPKIT_E2E_ANDROID:-0}" = "1" ]; then
    bash tools/appkit/android_check.sh > "$WORK/appkit_android.log" 2>&1 || AKRC=1
fi
if [ "$AKRC" -eq 0 ]; then
    ok
    tail -n 1 "$WORK/appkit_platforms.log" | sed 's/^/   /' || true
    grep -E '^(appkit e2e:|newapp:|appkit kit:|SKIP)' "$WORK/appkit_e2e.log" "$WORK/appkit_newapp.log" "$WORK/appkit_kit.log" | sed 's/^/   /' || true
else
    bad "tools/appkit failed (see .test-work/appkit_*.log)"
    grep -E 'FAIL' "$WORK"/appkit_*.log | head -12 | sed 's/^/   /' || true
fi

echo "== 77. async IO: a thousand connections, a window and the loop, real wss (tools/async/run.sh) =="
# tests/2120-2125 (section 3) are the in-process half: the loop (epoll and poll), streams, TLS,
# the HTTP client, the WebSocket client, posting from threads. Here: 1000 connections held
# against Python asyncio in both directions, the window + loop probe on an Xvfb, the WebSocket
# client against real wss:// echo services (skipped without a route), and the Windows build
# under Wine (skipped without Wine/mingw).
bash tools/async/run.sh > "$WORK/async.log" 2>&1 && ASRC=0 || ASRC=$?
if [ "$ASRC" -eq 0 ]; then
    ok
    grep -E '^(conn:|ui:|ASYNC)|^  (ok|skip)   .*(wss|connections)' "$WORK/async.log" | sed 's/^/   /' | head -12 || true
else
    bad "tools/async/run.sh failed (see .test-work/async.log)"
    grep -E 'FAIL' "$WORK/async.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 78. packaging: installers, packages, icons (tools/pack/, lib/pack/, docs/PACKAGING.md) =="
# lib/pack's unit tests are in tests/2200-2203 (section 3): the shortcut writer, the icon formats, the
# installer payload, a whole install / upgrade / uninstall without Windows. Here: tools/pack/test/run.sh
# builds the Firn parts (icons tool, installer stub, self-extract stub) and runs checks.py -- every writer
# (.deb, .rpm, tar.gz, SquashFS/AppImage, self-extracting .run, .opk, .app/.dmg, zip, NSIS script, PE icon
# resource, manifest + Ed25519 signatures) against an independent reader: dpkg-deb, `dpkg -i` and `rpm -i` in
# a container, unsquashfs, the AppImage runtime, OrientOS's opk.py byte for byte, the store's opkleser, makensis,
# xorriso, a store tool in a throw-away repository. PACK_WINE=1 adds windows.sh: the Windows installer under
# Wine (silent and window install, shortcuts read by an independent parser and started by Wine's shell,
# the registry entry, upgrade, uninstall and its leftovers, cancel, NSIS, the portable zip; PACK_WINE_APP=1 also
# the appkit template's window on the Win32 back end). Readers that are not installed SKIP.
bash tools/pack/test/run.sh > "$WORK/pack.log" 2>&1 && PKRC=0 || PKRC=$?
if [ "${PACK_WINE:-0}" = "1" ]; then
    PACK_WINE=1 PACK_WINE_APP=${PACK_WINE_APP:-1} bash tools/pack/test/run.sh > "$WORK/pack_wine.log" 2>&1 || PKRC=1
fi
if [ "$PKRC" -eq 0 ]; then
    ok
    show_lines -E '^(pack checks:|windows.sh:|SKIP)' "$WORK"/pack*.log | sed 's/^/   /'
else
    bad "tools/pack/test failed (see .test-work/pack*.log)"
    show_lines -E 'FAIL' "$WORK"/pack*.log | head -12 | sed 's/^/   /'
fi

echo "== 79. UI extras: QR codes against qrcodegen / python-qrcode / ZXing-C++, and the human texts against ICU (tools/qr/, tools/uiextras/) =="
# The fUi parts of the same wave (rich text, selection and copy, highlighting, animated pictures,
# the kit in the accessibility tree, touch, right to left, the QR widget) are section 18q of
# tools/fui/run.sh; their library tests are tests/2240-2242 (section 3). Here the two that are
# held against other implementations: lib/qr (the encoder's modules identical with Nayuki's
# reference encoder for every version, level and mask; every code read back by ZXing-C++; the
# decoder on pictures that get worse -- rotated, warped, blurred, damaged, cluttered -- with
# ZXing-C++ as the yardstick) and lib/i18n/human.fi (relative times, byte sizes, date styles,
# percent, lists, zones against ICU 72). SKIP (exit 0) without the Python packages.
UXRC=0
sh tools/qr/run.sh > "$WORK/qr_run.log" 2>&1 || UXRC=1
sh tools/uiextras/run.sh > "$WORK/uiextras_run.log" 2>&1 || UXRC=1
if [ "$UXRC" -eq 0 ]; then
    ok
    show_lines -E '^(cases|human:|total|QR PASSED|UIEXTRAS PASSED|  SKIP)' "$WORK/qr_run.log" "$WORK/uiextras_run.log" | sed 's/^/   /'
else
    bad "tools/qr or tools/uiextras failed (see .test-work/qr_run.log, uiextras_run.log)"
    show_lines -E 'FAIL|DIFF|Traceback|Error' "$WORK/qr_run.log" "$WORK/uiextras_run.log" | head -12 | sed 's/^/   /'
fi

echo "== 80. downloads and sign-in: net.download, auth.jose/oauth/msa, appkit.fleitec_login (tools/download/, tools/oauth/) =="
# tests/2140 (download manager against an in-process server), tests/2150-2153 (JWT against tokens signed
# by Python's cryptography, OAuth units, the Microsoft chain's bodies, Sign in with Fleitec-ID against
# an in-process ID server) are in section 3. Here: the Python-side servers that misbehave on purpose.
#   tools/download/run.sh  net.download against fake_server.py (resume, retry, backoff, mirrors, ETag, cancel,
#                          rate limit, keep-alive; the real Mojang CDN when there is a route); Wine
#   tools/oauth/run.sh     auth.oauth against fake_idp.py (PKCE, loopback redirect under attack, device flow,
#                          refresh rotation, id_token refusals, keyring) and auth.msa against fake_msa.py
#                          (+ the real hosts with bogus credentials when there is a route); Wine
bash tools/download/run.sh > "$WORK/download.log" 2>&1 && DLRC=0 || DLRC=$?
bash tools/oauth/run.sh > "$WORK/oauth.log" 2>&1 && OARC=0 || OARC=$?
show_lines -E 'passed|SKIP|windows' "$WORK/download.log" "$WORK/oauth.log" | sed 's/^[^:]*://; s/^/   /'
if [ "$DLRC" -eq 0 ] && [ "$OARC" -eq 0 ]; then
    ok
else
    bad "tools/download/run.sh or tools/oauth/run.sh failed (see .test-work/download.log, oauth.log)"
    grep -E 'FAIL|Traceback' "$WORK/download.log" "$WORK/oauth.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 81. compression: zstd, xz/LZMA2, Brotli, bzip2, LZ4, gzip against libzstd, liblzma, libbrotli, libbz2, liblz4, zlib (tools/compress/run.sh) =="
# lib/compress has its own positive tests (tests/2180..2189, in every build level above). This section holds it against
# the reference implementations in BOTH directions -- a corpus compressed by them and decoded here (whole buffer and
# streaming from a descriptor), what the encoders here write read back by them, zstd dictionaries trained by
# `zstd --train`, every cut and 180 damaged copies per format, a 64 MiB bomb under limits -- in dev-fast, release-fast
# and release-safe, then net.http's Content-Encoding br/zstd against python's http.server, then the AArch64 build under
# qemu and the Windows build under Wine (docs/COMPRESSION.md).
bash tools/compress/run.sh > "$WORK/compress.log" 2>&1 && CMPRC=0 || CMPRC=$?
if [ "$CMPRC" -eq 0 ]; then
    ok
    show_lines -E '^(checks:|http checks:|   SKIP)' "$WORK/compress.log" | sed 's/^/   /'
else
    bad "tools/compress/run.sh failed (see .test-work/compress.log)"
    show_lines -E 'FAIL|Traceback|Error' "$WORK/compress.log" | head -12 | sed 's/^/   /'
fi

echo "== 82. the embedded database against SQLite (tools/db/run.sh, lib/db, docs/DB.md) =="
# tests/2160-2165 and examples/db_*.fi are in section 3. Here lib/db is held against Python's sqlite3, a real
# SQLite: the parser, 25,000 constant expressions, trees edited by lib/db and read by SQLite, 106 SELECTs, DML/DDL and
# 1,500 random statements, a process killed at every commit event, SQLite and lib/db processes on one file, 1,500
# damaged files; then the same programs on x86_64-windows under Wine. tools/db/winkit.sh packs it for a real Windows PC.
bash tools/db/run.sh > "$WORK/db.log" 2>&1 && DBRC=0 || DBRC=$?
show_lines -E 'differences|ALL OK|damaged files|SKIP|crash points|kills' "$WORK/db.log" | sed 's/^/   /' | head -20
if [ "$DBRC" -eq 0 ]; then
    ok
else
    bad "tools/db/run.sh failed (see .test-work/db.log)"
    grep -E 'FAIL|FAILED|Traceback' "$WORK/db.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 83. the desktop libraries against programs nobody here wrote (tools/desktop/run.sh, round DESKTOP) =="
# net.dbus (every D-Bus type both ways against libdbus), desktop.tray (a StatusNotifierWatcher and a dbusmenu
# client in libdbus), desktop.notify (a notification server in libdbus), desktop.autostart (the Desktop Entry
# spec's reading and GLib), audio (a real pulseaudio read back with parec/pactl, ffmpeg for the decoder),
# files dropped on a window (XDND from GTK 3 and from python-xlib), the clipboard against GTK 3's (also std.clipboard,
# the windowless wrapper: text, 1.5 MiB, PNG, clear; tools/desktop/clipboard_check.py), the
# command line channel of appkit.single_instance (tests/2221) -- and the Windows builds under Wine (tray with
# the icon read off the screen, balloons, the Run key read by MSVCRT, waveOut into ALSA's file plugin,
# the Windows clipboard against GTK, WM_DROPFILES, ReadDirectoryChangesW, named pipes). Parts whose tools
# are missing SKIP (exit 0 for them). Linux only: DESKTOP_WINDOWS=0 skips the Wine half.
if [ "${DESKTOP_WINDOWS:-1}" = "1" ]; then
    bash tools/desktop/run.sh > "$WORK/desktop.log" 2>&1 && DKRC=0 || DKRC=$?
else
    bash tools/desktop/run.sh linux > "$WORK/desktop.log" 2>&1 && DKRC=0 || DKRC=$?
fi
if [ "$DKRC" -eq 0 ]; then
    ok
    show_lines -E '^(  SKIP|desktop:)' "$WORK/desktop.log" | sed 's/^/   /'
else
    bad "tools/desktop/run.sh failed (see .test-work/desktop.log)"
    show_lines -E 'FAIL' "$WORK/desktop.log" | head -12 | sed 's/^/   /'
fi

echo "== 100. the block cache of rt.heap_alloc, counted at the kernel's door (tools/rtcache/run.sh, OpenPlan r66) =="
# `heap_alloc` used to be one mmap per block and `heap_free` one munmap. Freed blocks of up to 16 pages are now
# kept (zeroed again on the way out); 200,000 rounds of alloc/free reach the kernel 70 times instead of ~400,000,
# with the counter-check (a program that never frees must still cost one mmap per block). The behaviour of the
# blocks (zero, reuse, limit, four threads) is tests/2244_rt_block_cache.fi.
bash tools/rtcache/run.sh > "$WORK/rtcache.log" 2>&1 && RCRC=0 || RCRC=$?
if [ "$RCRC" -eq 0 ]; then
    ok
    show_lines -E '^   ' "$WORK/rtcache.log" | sed 's/^/ /'
else
    bad "tools/rtcache/run.sh failed (see .test-work/rtcache.log)"
    show_lines -E 'FAIL|error' "$WORK/rtcache.log" | head -8 | sed 's/^/   /'
fi

echo "== 101. std.testkit end to end: firnc --test over assertions, script style, assert in main (tools/testkit/run.sh, r311) =="
# tests/2340_std_testkit.fi (section 3) runs every assertion FAILING in a forked child. Here the real consumers:
# `firnc --test` reports a failed assertion with its text and the test's position and exits 1, the script style
# prints the format of OpenPlan's Python check() and exits 0/1, an assert in a plain main ends with exit code 101,
# plus counter-checks (docs/SKRIPT-LIBS.md).
bash tools/testkit/run.sh > "$WORK/testkit.log" 2>&1 && TKRC=0 || TKRC=$?
if [ "$TKRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/testkit.log" | sed 's/^/   /'
else
    bad "tools/testkit/run.sh failed (see .test-work/testkit.log)"
    grep FAIL "$WORK/testkit.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 113. std.csv against Python's csv module, and a fuzz run (tools/csv_cross/run.sh, r313) =="
# tests/2300-2302 and examples/csv_report.fi are in section 3. Here lib/std/csv.fi is held against csv.reader / csv.writer:
# thousands of random inputs with hostile bytes (read over memory and streamed with read sizes 1, 3, 64, 65536; strict and
# non-strict; rows, error kind and error line; writer output and read back), then a fuzz run of the parser built with
# --opt-level=release-safe (memory against stream, round trip of random tables, memory flat), and two counter-checks (a
# library with a planted bug has to be caught). CSV_CASES / CSV_FUZZ / CSV_SEEDS scale it.
bash tools/csv_cross/run.sh > "$WORK/csv_cross.log" 2>&1 && CSVRC=0 || CSVRC=$?
if [ "$CSVRC" -eq 0 ]; then
    ok
    show_lines -E '^csv_cross:|counter-check' "$WORK/csv_cross.log" | sed 's/^/   /'
else
    bad "tools/csv_cross/run.sh failed (see .test-work/csv_cross.log)"
    grep -E 'FAIL|DIFF|differ' "$WORK/csv_cross.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 102. std.fsx against Python and cp: 500 random trees, 150 files, 6000 path pairs, 6000 fnmatch pairs (tools/fsx_cross/run.sh, r314) =="
# tests/2341 (temp dirs, registry, copy_file) and tests/2342 (fnmatch, copy_tree, walk, paths) are in section 3.
# Here std.fsx is held against shutil.copytree and `cp -a` on random trees (plain / ignore / dirs_exist_ok /
# follow symlinks; content, modes, links, empty directories), copy_file against `cp -p`, normpath/abspath/relpath
# against os.path and fnmatch against fnmatch.fnmatchcase, with a self-test that the comparison strikes
# (docs/SKRIPT-LIBS.md).
bash tools/fsx_cross/run.sh > "$WORK/fsx_cross.log" 2>&1 && FXRC=0 || FXRC=$?
if [ "$FXRC" -eq 0 ]; then
    ok
    show_lines -E '^(selftest|trees|files|paths|fnmatch|fsx_cross: seed)' "$WORK/fsx_cross.log" | sed 's/^/   /'
else
    bad "tools/fsx_cross/run.sh failed (see .test-work/fsx_cross.log)"
    grep -E 'MISMATCH|FAIL|Traceback' "$WORK/fsx_cross.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 114. std.glob against Python's glob and fnmatch modules (tools/glob_cross/run.sh, r314) =="
# tests/2310, 2311 and examples/glob_find.fi are in section 3. Here lib/std/glob.fi is held against glob.glob(recursive=True,
# root_dir=..., include_hidden=...) on random directory trees (files, directories, links to files and directories, broken links,
# hidden names, accented/euro/emoji names, names that hold glob characters), against fnmatch.fnmatchcase on random patterns
# and names (classes with backwards ranges included) and against glob.escape -- in the four build stages -- and three
# counter-checks (a library with a planted bug has to be caught). GLOB_TREES / GLOB_SEEDS scale it.
bash tools/glob_cross/run.sh > "$WORK/glob_cross.log" 2>&1 && GLRC=0 || GLRC=$?
if [ "$GLRC" -eq 0 ]; then
    ok
    show_lines -E '^glob_cross:|counter-check' "$WORK/glob_cross.log" | sed 's/^/   /'
else
    bad "tools/glob_cross/run.sh failed (see .test-work/glob_cross.log)"
    grep -E 'FAIL|DIFF|differ' "$WORK/glob_cross.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 115. std.stats against Python (tools/stats_cross/run.sh, SKRIPT-LIBS r316) =="
# 5200 random data sets in 16 families (ties, 1e-100..1e100, ill-conditioned, denormals, byte values, cancellation)
# through lib/std/stats.fi and compared with math.fsum, statistics.* and numpy (median, percentile, var, histogram).
# The deviation is measured in ULP per statistic and family; the other three build levels must answer byte for byte
# like the first. Unit tests: tests/2350_std_total_cmp.fi, 2351-2353_std_stats*.fi.
FIRNC="$FIRNC" bash tools/stats_cross/run.sh > "$WORK/stats_cross.log" 2>&1 && SCRC=0 || SCRC=$?
if [ "$SCRC" -eq 0 ]; then
    ok
    show_lines -E '^  (max ulp overall|percentile vs|cases above|compared values|histogram:)' "$WORK/stats_cross.log" | sed 's/^/ /'
else
    bad "tools/stats_cross/run.sh failed (see .test-work/stats_cross.log)"
    show_lines -E 'FAIL|mismatch|MISMATCH' "$WORK/stats_cross.log" | head -8 | sed 's/^/   /'
fi

echo "== 116. json_write_opts against Python's json.dumps (tools/jsonsort_cross/run.sh, SKRIPT-LIBS r315) =="
# 3300 random documents x 11 variants (sort_keys, indent=N/"\t", ensure_ascii, separators) compared byte for byte with
# json.dumps -- floats as repr(), keys by code point, nesting up to 120 deep -- plus a writer fuzz run (20,000 mutated
# documents: parse -> write -> parse -> write must be a fixed point). The other three build levels answer byte for byte
# like the first. Unit tests: tests/2360_std_json_sort.fi, tests/2361_std_json_sort_big.fi.
FIRNC="$FIRNC" bash tools/jsonsort_cross/run.sh > "$WORK/jsonsort_cross.log" 2>&1 && JSRC=0 || JSRC=$?
if [ "$JSRC" -eq 0 ]; then
    ok
    show_lines -E '^  (jsonsort cross-check|content|mismatches|writer fuzz \[release-fast\])' "$WORK/jsonsort_cross.log" | sed 's/^/ /'
else
    bad "tools/jsonsort_cross/run.sh failed (see .test-work/jsonsort_cross.log)"
    show_lines -E 'FAIL|MISMATCH' "$WORK/jsonsort_cross.log" | head -8 | sed 's/^/   /'
fi

echo "== 117. firn-run: scripts with a #! line, the executable cache (tools/script_port/test_firn_run.sh, r316) =="
# `#!` on line 1 is skipped by both lexers (tests/2390_shebang.fi, 2391, tests/neg/shebang_*.fi, lex_compare). This section runs
# tools/script_port/firn-run: cache hit, rebuild after a change of the script / of an imported module / of a FIRNLIB module,
# touch without change, parallel cold starts, compile error (exit 125), arguments with blanks, stdin, --no-cache, --clean, age/size limit.
FIRNC="$FIRNC" bash tools/script_port/test_firn_run.sh > "$WORK/firnrun.log" 2>&1 && FRRC=0 || FRRC=$?
if [ "$FRRC" -eq 0 ]; then
    ok
    tail -1 "$WORK/firnrun.log" | sed 's/^/   /' || true
else
    bad "tools/script_port/test_firn_run.sh failed (see .test-work/firnrun.log)"
    grep -E 'FAIL' "$WORK/firnrun.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 119. tuples in BOTH compilers (tools/tuples/run.sh, GAPS B5) =="
# `(A, B)`, `(a, b)`, `t.0`, `let (a, b) = f()` and `-> (A, B)`: a tuple is a struct with the fields 0, 1, .. The
# positive programs (layout and ABI of every size, drop order, modules, generics, the swap that reads its own target)
# and every refused program (pattern of the wrong size, partial move out of a tuple with a `drop`, ...) go through
# firnc0 AND firnc1 with the same verdict, and the syntax trees of the core programs are equal (ast-canon vs astdump).
FIRNC="$FIRNC" bash tools/tuples/run.sh > "$WORK/tuples.log" 2>&1 && TURC=0 || TURC=$?
if [ "$TURC" -eq 0 ]; then
    ok
    show_lines -E '^  tuples: ' "$WORK/tuples.log" | sed 's/^/ /'
else
    bad "tools/tuples/run.sh failed (see .test-work/tuples.log)"
    grep -E 'DIFFERENT|WRONG|FAILED' "$WORK/tuples.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 118. type aliases in BOTH compilers (tools/typealias/run.sh, GAPS B14) =="
# `type Idx = u32` is another name for the same type: the positive programs, the importing module in front of the
# module it imports, a chain over three modules and every refused program (cycle, duplicate, generic alias, struct
# clash, type arguments at a use, methods on a pointer alias, ...) go through firnc0 AND firnc1 with the same verdict.
FIRNC="$FIRNC" bash tools/typealias/run.sh > "$WORK/typealias.log" 2>&1 && TARC=0 || TARC=$?
if [ "$TARC" -eq 0 ]; then
    ok
    show_lines -E '^  typealias: ' "$WORK/typealias.log" | sed 's/^/ /'
else
    bad "tools/typealias/run.sh failed (see .test-work/typealias.log)"
    grep -E 'DIFFERENT|WRONG|FAILED' "$WORK/typealias.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 111. regex lookaround against Python's re, and the measured worst case (tools/regex_look/run.sh, r320) =="
# (?=X) (?!X) (?<=X) (?<!X) on 6,000 random patterns without backreferences (and the two OpenPlan patterns) in
# every build stage, first match + every group offset + the replace-all result, with a counter-check (the
# lookahead questions inverted must FAIL); the old cross-check (tools/libmvp/check_regex.py) stays green; and the
# growth per doubling of the text for the patterns whose lookahead reads the rest of the text from every position
# (quadratic, nested ones too, never exponential) against a linear baseline. REGEX_LOOK_FAST=1: one stage.
FIRNC="$FIRNC" bash tools/regex_look/run.sh > "$WORK/regex_look.log" 2>&1 && RLRC=0 || RLRC=$?
if [ "$RLRC" -eq 0 ]; then
    ok
    show_lines -E '^  regex: ' "$WORK/regex_look.log" | sed 's/^/ /'
else
    bad "tools/regex_look/run.sh failed (see .test-work/regex_look.log)"
    grep -E 'FAIL|DIFF|TOO FAST' "$WORK/regex_look.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 110. std.xml against Python's expat / xml.etree, mutated documents and fuzz (tools/xml_cross/run.sh, r319) =="
# 3,000 random well-formed documents and the tree expat builds for them (through xml.etree's TreeBuilder),
# compared tree for tree, plus round trip; 6,000 byte-mutated documents where Python decides accepted/refused
# (only the documented deviations of std.xml's HONEST list may differ, and they are counted); fuzz in every
# build stage with an unmapped page behind the input (no over-read), release-safe (no overflow), a round trip of
# whatever is accepted and an RSS check (no leak); counter-checks (the guard page kills an over-read, a
# damaged expectation is noticed); a 24 MB document for the speed. XML_FAST=1: release-safe only.
FIRNC="$FIRNC" bash tools/xml_cross/run.sh > "$WORK/xml_cross.log" 2>&1 && XMRC=0 || XMRC=$?
if [ "$XMRC" -eq 0 ]; then
    ok
    show_lines -E '^  xml: ' "$WORK/xml_cross.log" | sed 's/^/ /'
else
    bad "tools/xml_cross/run.sh failed (see .test-work/xml_cross.log)"
    grep -E 'FAIL|differs|DIFF' "$WORK/xml_cross.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 118. std.dynlib: dlopen/dlsym on Linux, LoadLibrary + the Win64 call gate on Windows, a real GL context each (tools/ffi/run.sh, docs/FFI.md) =="
# #[link_lib(c)] makes a program (and only that program) a dynamically linked ELF; libc, libm, libEGL + libGLESv2 are
# called through function pointers (headless and on Xvfb). On Windows LoadLibraryA/GetProcAddress + win64_call load
# kernel32/msvcrt/user32/gdi32/opengl32 and open a wgl context under Wine. A missing environment is SKIP, not FAIL.
FIRNC="$FIRNC" bash tools/ffi/run.sh > "$WORK/ffi.log" 2>&1 && FFRC=0 || FFRC=$?
if [ "$FFRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)' "$WORK/ffi.log" | sed 's/^/ /'
else
    bad "tools/ffi/run.sh failed (see .test-work/ffi.log)"
    grep -E 'FAIL' "$WORK/ffi.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 119. OpenGL 3.3 voxel back end (lib/gpu/gl_mc.fi) against the CPU rasterizer, Linux + Windows twin under Wine (tools/gpu/run.sh, docs/GPU.md) =="
# Same Backend calls on mc_raster and on GL (Mesa llvmpipe): triangle, textured quad, cut-out, voxel chunk, fog, camera inside,
# far from the origin -- coverage + PSNR thresholds (the GL rasterizer is float, mc_raster snaps to 1/16 px, so NOT byte equal),
# ms/frame GPU vs CPU. A missing libEGL / Wine / Xvfb is SKIP, not FAIL.
FIRNC="$FIRNC" bash tools/gpu/run.sh > "$WORK/gpu.log" 2>&1 && GPRC=0 || GPRC=$?
if [ "$GPRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|metric' "$WORK/gpu.log" | sed 's/^/ /'
else
    bad "tools/gpu/run.sh failed (see .test-work/gpu.log)"
    grep -E 'FAIL|scene .*FAIL' "$WORK/gpu.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 126. Vulkan 1.0 layer (lib/gpu/vk.fi): loader via dynlib, offscreen triangle vs mc_raster / float CPU reference, X11 swapchain (xlib + xcb), no-loader path (tools/gpu/vk/run.sh, docs/GL-VS-VULKAN.md) =="
# Mesa lavapipe + Xvfb. A missing libvulkan / ICD / Xvfb is SKIP. Only lavapipe is proven; a real GPU driver is UNTESTED.
FIRNC="$FIRNC" bash tools/gpu/vk/run.sh > "$WORK/vk.log" 2>&1 && VKRC=0 || VKRC=$?
if [ "$VKRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|metric' "$WORK/vk.log" | sed 's/^/ /'
else
    bad "tools/gpu/vk/run.sh failed (see .test-work/vk.log)"
    grep -E 'FAIL' "$WORK/vk.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 126b. Vulkan compute kernels written from Firn (tools/gpu/compute/run.sh, docs/GPU-COMPUTE.md) =="
FIRNC="$FIRNC" bash tools/gpu/compute/run.sh > "$WORK/gpu_compute.log" 2>&1 && VCRC=0 || VCRC=$?
if [ "$VCRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)' "$WORK/gpu_compute.log" | sed 's/^/ /'
else
    bad "tools/gpu/compute/run.sh failed (see .test-work/gpu_compute.log)"
    grep -E 'FAIL|error' "$WORK/gpu_compute.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 128. fUi window host over a GL window: present hook (lib/plat/fuiwin.fi) + lib/plat/fuiwingl.fi, X11 EGL/GLX and WGL (Wine) against the PutImage path (tools/gpu/fuigl/run.sh, docs/GPU.md) =="
# Xvfb + Mesa llvmpipe: the X server's picture of the GL path equals the CPU path (PSNR >= 34, byte equal in practice), also after a resize;
# a failing GL hook falls back to the CPU path; repaint time of both paths. A missing libEGL / Xvfb / xwd is SKIP. Only Mesa is proven.
FIRNC="$FIRNC" bash tools/gpu/fuigl/run.sh > "$WORK/fuigl.log" 2>&1 && FGRC=0 || FGRC=$?
if [ "$FGRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|metric' "$WORK/fuigl.log" | sed 's/^/ /'
else
    bad "tools/gpu/fuigl/run.sh failed (see .test-work/fuigl.log)"
    grep -E 'FAIL' "$WORK/fuigl.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 129. EWMH under a real window manager (openbox on Xvfb): _NET_WM_STATE_FULLSCREEN on/off + focus events of a GL window (tools/gpu/win/wm_run.sh, docs/GPU.md) =="
FIRNC="$FIRNC" bash tools/gpu/win/wm_run.sh > "$WORK/wmprobe.log" 2>&1 && WMRC=0 || WMRC=$?
if [ "$WMRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|window manager' "$WORK/wmprobe.log" | sed 's/^/ /'
else
    bad "tools/gpu/win/wm_run.sh failed (see .test-work/wmprobe.log)"
    grep -E 'FAIL' "$WORK/wmprobe.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 131. WebGL2 back end (lib/gpu/glweb.fi) in headless Chromium: same mc_backend.Backend table as gl_mc, voxel scenes vs mc_raster in-module + canvas snapshots vs native frames, PSNR >= 34 (tools/gpu/web/run.sh, docs/WEBGL2.md) =="
# Chromium WebGL2 on SwiftShader (software; no GPU on this server). A missing chromium / numpy / PIL is SKIP. A real GPU, Firefox, Safari and mobile browsers are UNTESTED.
FIRNC="$FIRNC" bash tools/gpu/web/run.sh > "$WORK/webgl2.log" 2>&1 && WGRC=0 || WGRC=$?
if [ "$WGRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|RESULT|canvas vs native' "$WORK/webgl2.log" | sed 's/^/ /'
else
    bad "tools/gpu/web/run.sh failed (see .test-work/webgl2.log)"
    grep -E 'FAIL' "$WORK/webgl2.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 133. WebGL2 scene layer (lib/gpu/glweb_scene.fi: sky, tint, entity instancing + cull, HUD) in headless Chromium against mc_raster + mc_sky + mc_hud, PSNR >= 34, cull on/off byte equal (tools/gpu/web/run_scene.sh, docs/WEBGL2.md) =="
# Chromium WebGL2 on SwiftShader only. Missing chromium / numpy / PIL is SKIP. Real GPU, Firefox, Safari, mobile and timer queries are UNTESTED / not implemented.
FIRNC="$FIRNC" bash tools/gpu/web/run_scene.sh > "$WORK/webgl2scene.log" 2>&1 && WSRC=0 || WSRC=$?
if [ "$WSRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|RESULT|canvas vs native' "$WORK/webgl2scene.log" | sed 's/^/ /'
else
    bad "tools/gpu/web/run_scene.sh failed (see .test-work/webgl2scene.log)"
    grep -E 'FAIL' "$WORK/webgl2scene.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 132. GL scene layer (lib/gpu/gl_scene.fi: sky, tint, entity instancing + cull, HUD, MSAA, window present) against the CPU path, PSNR >= 34, cull on/off byte equal (tools/gpu/mc/run.sh, docs/GPU.md) =="
# Mesa llvmpipe / Xvfb only; a real GPU is UNTESTED. Missing libEGL / Xvfb is SKIP.
FIRNC="$FIRNC" bash tools/gpu/mc/run.sh > "$WORK/glscene.log" 2>&1 && GSRC=0 || GSRC=$?
if [ "$GSRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)' "$WORK/glscene.log" | sed 's/^/ /'
else
    bad "tools/gpu/mc/run.sh failed (see .test-work/glscene.log)"
    grep -E 'FAIL' "$WORK/glscene.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 134. Graphics stack way E: Firn .so with C ABI (dlopen from C + ctypes), v128 min/max/div/sat/mul intrinsics (tools/stack_e/run.sh, docs/GRAPHICS-STACK-E-REQUIREMENTS.md) =="
FIRNC="$FIRNC" bash tools/stack_e/run.sh > "$WORK/stack_e.log" 2>&1 && SERC=0 || SERC=$?
if [ "$SERC" -eq 0 ]; then
    ok
    show_lines -E '^(ok|C host|Python host|known gap|metric|  metric)' "$WORK/stack_e.log" | sort -u | head -12 | sed 's/^/ /'
else
    bad "tools/stack_e/run.sh failed (see .test-work/stack_e.log)"
    grep -E 'FAIL' "$WORK/stack_e.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 135. Font fallback chain + CBDT/CBLC bitmap emoji + grapheme clusters (Pillow/FreeType, fontTools, regex \\X, GraphemeBreakTest; tools/fontfb/run.sh, docs/FONT-FALLBACK.md) =="
FIRNC="$FIRNC" bash tools/fontfb/run.sh > "$WORK/fontfb.log" 2>&1 && FFRC=0 || FFRC=$?
if [ "$FFRC" -eq 0 ]; then
    ok
    show_lines -E '^(RESULT|  (A|B|C|D|E|GraphemeBreakTest|random))' "$WORK/fontfb.log" | head -14 | sed 's/^/ /'
    grep -E 'SKIP' "$WORK/fontfb.log" | head -3 | sed 's/^/ /' || true
else
    bad "tools/fontfb/run.sh failed (see .test-work/fontfb.log)"
    grep -E 'FAIL|DIFF' "$WORK/fontfb.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 125. GL 3.3 core window: X11 (EGL on the Firn window's XID + GLX fallback) + Windows twin under Wine (tools/gpu/win/run.sh, lib/gpu/glwindow.fi, docs/GPU.md) =="
# Xvfb + Mesa llvmpipe: open, clear + read back the window framebuffer, swap, swap interval, resize, full screen request, DPI.
# A missing libEGL / Xvfb is SKIP (Wine part: SKIP without wine / mingw ld). Only Mesa is proven; a real GPU driver is UNTESTED.
FIRNC="$FIRNC" bash tools/gpu/win/run.sh > "$WORK/glwindow.log" 2>&1 && GWRC=0 || GWRC=$?
if [ "$GWRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|metric' "$WORK/glwindow.log" | sed 's/^/ /'
else
    bad "tools/gpu/win/run.sh failed (see .test-work/glwindow.log)"
    grep -E 'FAIL' "$WORK/glwindow.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 127. lib/input gamepads (evdev/joydev/XInput, SDL mapping, deadzone, hot-plug) + evdev raw keyboard/mouse, fake byte streams through a pipe (tools/input/pad_run.sh, docs/INPUT.md) =="
# No /dev/input and no /dev/uinput on the build machine: the read path is driven by a pipe carrying input_event bytes.
FIRNC="$FIRNC" bash tools/input/pad_run.sh > "$WORK/pad.log" 2>&1 && PADRC=0 || PADRC=$?
if [ "$PADRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)' "$WORK/pad.log" | sed 's/^/ /'
else
    bad "tools/input/pad_run.sh failed (see .test-work/pad.log)"
    grep -E 'FAIL' "$WORK/pad.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 130. lib/input text input / IME: pre-edit + commit events, dead keys + Compose engine, XIM pre-edit callbacks through C addresses, XIM (@im=none) on Xvfb, IMM32 twin builds (tools/input/text_run.sh, docs/INPUT.md) =="
FIRNC="$FIRNC" bash tools/input/text_run.sh > "$WORK/textinput.log" 2>&1 && TXTRC=0 || TXTRC=$?
if [ "$TXTRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)' "$WORK/textinput.log" | sed 's/^/ /'
else
    bad "tools/input/text_run.sh failed (see .test-work/textinput.log)"
    grep -E 'FAIL' "$WORK/textinput.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 137. Net: async.loop EV_RDHUP/EV_ET vs Python select.epoll/poll, IPv6 DNS name server on [::1] vs fake DNS, closure pin counter-check (tools/net/gate_run.sh, docs/ASYNC.md, docs/DNS.md, docs/CLOSURES.md; loopback only) =="
FIRNC="$FIRNC" bash tools/net/gate_run.sh > "$WORK/net137.log" 2>&1 && N137RC=0 || N137RC=$?
if [ "$N137RC" -eq 0 ]; then
    ok
    show_lines -E '^ +(ok|SKIP)' "$WORK/net137.log" | sed 's/^/ /'
else
    bad "tools/net/gate_run.sh failed (see .test-work/net137.log)"
    grep -E 'FAIL' "$WORK/net137.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 136. fUi window text input through the platform input method (apphost wiring r444b, opt-in plat.fuiime): typing, dead key + Compose, pre-edit + commit, click / Tab during pre-edit, XIM @im=none on Xvfb + xdotool; rumble is in gate 127 (tools/input/apphost_run.sh, docs/INPUT.md) =="
FIRNC="$FIRNC" bash tools/input/apphost_run.sh > "$WORK/apphost_ime.log" 2>&1 && AIMRC=0 || AIMRC=$?
if [ "$AIMRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)' "$WORK/apphost_ime.log" | sed 's/^/ /'
else
    bad "tools/input/apphost_run.sh failed (see .test-work/apphost_ime.log)"
    grep -E 'FAIL' "$WORK/apphost_ime.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 124. lib/input: raw keys / mouse state machine, relative mouse grab (X11 raw motion + warp fallback) under Xvfb+xdotool (tools/input/read_run.sh, docs/INPUT.md) =="
FIRNC="$FIRNC" bash tools/input/read_run.sh > "$WORK/rawinput.log" 2>&1 && RAWINRC=0 || RAWINRC=$?
if [ "$RAWINRC" -eq 0 ]; then
    ok
    show_lines -E '^ *(ok|SKIP)' "$WORK/rawinput.log" | sed 's/^/ /'
else
    bad "tools/input/read_run.sh failed (see .test-work/rawinput.log)"
    grep -E 'FAIL' "$WORK/rawinput.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 122. lib/gpu building blocks: gl_ext/gl_prog/gl_tex/gl_fbo/gl_query on llvmpipe + gpu.cull vs brute force (tools/gpu/ext/run.sh, docs/GPU.md) =="
# Shader program + uniform cache + UBO + instancing + multi indirect + timer queries + mipmaps/aniso/atlas bleed + MRT/MSAA; CPU culling
# (frustum, far origin, Hi-Z occlusion) against sampled references. Mesa llvmpipe only; no libEGL is SKIP for the GL half.
FIRNC="$FIRNC" bash tools/gpu/ext/run.sh > "$WORK/gpuext.log" 2>&1 && GXRC=0 || GXRC=$?
if [ "$GXRC" -eq 0 ]; then
    ok
    show_lines -E '^   (ok|SKIP)|metric' "$WORK/gpuext.log" | sed 's/^/ /'
else
    bad "tools/gpu/ext/run.sh failed (see .test-work/gpuext.log)"
    grep -E 'FAIL' "$WORK/gpuext.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 121. mc_audio: Minecraft listener/sources/blocks/categories/packets on audio.engine (tools/mc/audio/run.sh, docs/mc/audio.md) =="
# Pan, attenuation, Minecraft gain and pan law bit for bit against numpy float32 (3 stages), then tests/2766_mc_audio.fi through the real engine.
FIRNC="$FIRNC" bash tools/mc/audio/run.sh > "$WORK/mcaudio.log" 2>&1 && MARC=0 || MARC=$?
if [ "$MARC" -eq 0 ]; then
    ok
    show_lines -E 'cases:|RESULT' "$WORK/mcaudio.log" | sed 's/^/ /'
else
    bad "tools/mc/audio/run.sh failed (see .test-work/mcaudio.log)"
    grep -E 'FAIL' "$WORK/mcaudio.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 120. Ogg Vorbis decoder (lib/ton/vorbis*.fi, ogg.fi) against libsndfile, <= 1 LSB, plus mutation fuzz (tools/vorbis/run.sh, docs/VORBIS.md) =="
# tests/2780_vorbis.fi runs in every build stage above; this one holds the decoder against the reference (python3 soundfile)
# and feeds it mutated / truncated files (CRC repaired, so the damage reaches the decoder). No python soundfile: SKIP.
if python3 -c "import soundfile, numpy" > /dev/null 2>&1; then
    FIRNC="$FIRNC" bash tools/vorbis/run.sh 600 > "$WORK/vorbis.log" 2>&1 && VBRC=0 || VBRC=$?
    if [ "$VBRC" -eq 0 ]; then
        ok
        tail -n 1 "$WORK/vorbis.log" | sed 's/^/   /'
    else
        bad "tools/vorbis/run.sh failed (see .test-work/vorbis.log)"
        tail -n 8 "$WORK/vorbis.log" | sed 's/^/   /' || true
    fi
else
    ok
    echo "   SKIP (python3 soundfile/numpy missing)"
fi

echo "== 138. x86-64 frame layout: callee-saved save slots 8-aligned in every function (objdump-free --emit=asm check, mutation-proof) + deterministic layoutb2 GC reproducer (tools/frame/check.sh, r476/r477) =="
FIRNC="$FIRNC" bash tools/frame/check.sh > "$WORK/frame138.log" 2>&1 && F138RC=0 || F138RC=$?
if [ "$F138RC" -eq 0 ]; then
    ok
    show_lines -E '^ +ok' "$WORK/frame138.log" | sed 's/^/ /'
else
    bad "tools/frame/check.sh failed (see .test-work/frame138.log)"
    grep -E 'FAIL|BAD|crash' "$WORK/frame138.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 139. wasm: the same programs native and as WebAssembly under node, text form via wat2wasm, dispatch fallback, collector soak (tools/wasm/run.sh, r93) =="
# Long (every tests/*.fi, tests/opt/*.fi, examples/*.fi, 4 build levels); run it as its own stage/etappe.
# SKIP (ok) without node or wat2wasm.
if command -v node >/dev/null 2>&1 && command -v wat2wasm >/dev/null 2>&1; then
    JOBS=${WASM_JOBS:-16} FIRNC="$FIRNC" bash tools/wasm/run.sh > "$WORK/wasm139.log" 2>&1 && W139RC=0 || W139RC=$?
    if [ "$W139RC" -eq 0 ]; then
        ok
        tail -n 6 "$WORK/wasm139.log" | sed 's/^/   /'
    else
        bad "tools/wasm/run.sh failed (see .test-work/wasm139.log)"
        grep -E 'DIFFERENT|NATIVE|FAIL' "$WORK/wasm139.log" | head -12 | sed 's/^/   /' || true
    fi
else
    ok
    echo "   SKIP (node or wat2wasm missing)"
fi

echo "== 140. TOCTOU: no compiler-invented loads on attacker-writable memory (snapshot read exactly once; x86-64, aarch64, wasm32, all build levels; mutation-proof) + std.mem.read_once (tools/toctou/check.sh, docs/SECURITY-TOCTOU.md) =="
FIRNC="$FIRNC" bash tools/toctou/check.sh > "$WORK/toctou140.log" 2>&1 && F140RC=0 || F140RC=$?
if [ "$F140RC" -eq 0 ]; then
    ok
    show_lines -E '^ +ok' "$WORK/toctou140.log" | sed 's/^/ /'
else
    bad "tools/toctou/check.sh failed (see .test-work/toctou140.log)"
    grep -E 'FAIL' "$WORK/toctou140.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 141. WebGL2 context loss + restore in headless Chromium (WEBGL_lose_context; glweb_poll_context CTX_LOST / CTX_RESTORED; frame after restore byte equal to the frame before; rAF frame loop of glweb.js) + browser gamepad smoke with a faked navigator.getGamepads (tools/gpu/web/run_loss.sh, docs/WEBGL2.md) =="
# Chromium WebGL2 on SwiftShader only; missing chromium is SKIP. A real GPU reset, Firefox, Safari and mobile are UNTESTED. Frames are timer driven (virtual time never fires rAF).
FIRNC="$FIRNC" bash tools/gpu/web/run_loss.sh > "$WORK/webglloss141.log" 2>&1 && F141RC=0 || F141RC=$?
if [ "$F141RC" -eq 0 ]; then
    ok
    show_lines -E 'SKIP|RESULT' "$WORK/webglloss141.log" | sed 's/^/ /'
else
    bad "tools/gpu/web/run_loss.sh failed (see .test-work/webglloss141.log)"
    grep -E 'FAIL' "$WORK/webglloss141.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 148. differential test firnc0 against firnc1 (419 generated programs: errors, overflow, casts, shifts, layout, ABI, optimized builds; tools/diff_c0c1.sh, tests/diff, r900) =="
# Heavy (about 4 minutes on an idle machine): the whole corpus at four build levels in both compilers.
FIRNC="$FIRNC" bash tools/diff_c0c1.sh > "$WORK/diff148.log" 2>&1 && F148RC=0 || F148RC=$?
if [ "$F148RC" -eq 0 ]; then
    ok
    show_lines -E '^(programs|DEVIATIONS|UNSUPPORTED)' "$WORK/diff148.log" | sed 's/^/ /'
else
    bad "tools/diff_c0c1.sh failed (see .test-work/diff148.log)"
    grep -E '^DEVIATION' "$WORK/diff148.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 149. memory-safety UB probes recorded per build level (tools/safety/run.sh against tools/safety/expected.txt, docs/SAFETY.md; tools/safety/pe.sh: Windows .rdata read-only; tools/safety/fuzz_frontend.py: mutated programs must never crash a front-end) =="
FIRNC="$FIRNC" bash tools/safety/run.sh > "$WORK/safety149.log" 2>&1 && F149RC=0 || F149RC=$?
FIRNC="$FIRNC" bash tools/safety/pe.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" bash tools/safety/moves.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" bash tools/safety/send.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" bash tools/nogc/run.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" bash tools/safety/borrow.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" bash tools/safety/unsafe/run.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" bash tools/safety/unsafe_ratchet.sh >> "$WORK/safety149.log" 2>&1 || F149RC=1
FIRNC="$FIRNC" python3 -I tools/safety/fuzz_frontend.py --runs 80 --seed 7 >> "$WORK/safety149.log" 2>&1 || F149RC=1
if [ "$F149RC" -eq 0 ]; then
    ok
    tail -2 "$WORK/safety149.log" | sed 's/^/ /'
else
    bad "tools/safety/run.sh failed (see .test-work/safety149.log)"
    grep -E '^[-+][a-z]|^FAIL' "$WORK/safety149.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 150. scene3d: software 3D renderer and video (lib/scene3d: mesh, curves, rasterizer, overlay labels, camera keys, timeline; tools/scene3d/run.sh renders a clip and a still, ffprobe checks frames, size, codec; tests/6300-6307 run in section 3) =="
FIRNC="$FIRNC" bash tools/scene3d/run.sh > "$WORK/scene3d150.log" 2>&1 && F150RC=0 || F150RC=$?
if [ "$F150RC" -eq 0 ]; then
    ok
    tail -1 "$WORK/scene3d150.log" | sed 's/^/ /'
else
    bad "tools/scene3d/run.sh failed (see .test-work/scene3d150.log)"
    grep -E 'FAIL' "$WORK/scene3d150.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 151. stability: edition flag and manifest key in both compilers (tools/edition/run.sh), frozen golden corpus, rejected programs and std core API diff (tools/stability/run.sh, docs/STABILITY.md) =="
FIRNC="$FIRNC" bash tools/edition/run.sh > "$WORK/edition151.log" 2>&1 && F151ERC=0 || F151ERC=$?
if [ "$F151ERC" -eq 0 ]; then
    ok
    tail -1 "$WORK/edition151.log" | sed 's/^/ /'
else
    bad "tools/edition/run.sh failed (see .test-work/edition151.log)"
    grep -E 'DIFFERENT' "$WORK/edition151.log" | head -12 | sed 's/^/   /' || true
fi
FIRNC="$FIRNC" bash tools/stability/run.sh > "$WORK/stability151.log" 2>&1 && F151RC=0 || F151RC=$?
if [ "$F151RC" -eq 0 ]; then
    ok
    tail -1 "$WORK/stability151.log" | sed 's/^/ /'
else
    bad "tools/stability/run.sh failed (see .test-work/stability151.log)"
    grep -E 'BROKEN|BREAKING' "$WORK/stability151.log" | head -12 | sed 's/^/   /' || true
fi

echo "== 152. tooling: firn new templates (tools/firn/test_templates.sh), diagnostic helps in firnc0 and firnc1 (tools/diag/run.sh), the book examples (tools/book/run.sh), the AI reference examples (tools/llmdoc/check.sh) =="
for T152 in "tools/firn/test_templates.sh" "tools/diag/run.sh" "tools/book/run.sh" "tools/llmdoc/check.sh"; do
    FIRNC="$FIRNC" bash "$T152" > "$WORK/tooling152.log" 2>&1 && F152RC=0 || F152RC=$?
    if [ "$F152RC" -eq 0 ]; then
        ok
        tail -1 "$WORK/tooling152.log" | sed 's/^/ /'
    else
        bad "$T152 failed (see .test-work/tooling152.log)"
        grep -E 'FAIL|ERROR' "$WORK/tooling152.log" | head -12 | sed 's/^/   /' || true
    fi
done

echo "== 153. app ABI: every fUi example builds for wasm32-browser, its imports are inside tools/wasm/app_abi_imports.txt, the notebook app runs in the node host (type, Save, restart) -- the OrientOS half is tools/wasmhost/abi.sh in Osum (tools/wasm/abicheck.sh) =="
if command -v node >/dev/null 2>&1 && command -v wasm-objdump >/dev/null 2>&1; then
    FIRNC="$FIRNC" bash tools/wasm/abicheck.sh > "$WORK/abicheck153.log" 2>&1 && F153RC=0 || F153RC=$?
    if [ "$F153RC" -eq 0 ]; then
        ok
        tail -1 "$WORK/abicheck153.log" | sed 's/^/ /'
    else
        bad "tools/wasm/abicheck.sh failed (see .test-work/abicheck153.log)"
        grep -E 'FAIL' "$WORK/abicheck153.log" | head -12 | sed 's/^/   /' || true
    fi
else
    ok
    echo "   SKIP (node or wasm-objdump missing)"
fi

echo "== 154. the test programs through firnc1 at dev-fast; what firnc1 reports as unsupported is counted (tools/testcases/stage1.sh) =="
if FIRNC="$FIRNC" bash tools/testcases/stage1.sh > "$WORK/stage1_154.log" 2>&1; then
    ok
    grep -E '^STAGE1' "$WORK/stage1_154.log" | sed 's/^/   /' || true
else
    bad "tools/testcases/stage1.sh failed (see .test-work/stage1_154.log)"
    grep -E '^(RED|STAGE1)' "$WORK/stage1_154.log" | head -20 | sed 's/^/   /' || true
fi

echo "== 155. contracts: cache and differential test of the prover (tools/contracts/run.sh) =="
if FIRNC="$FIRNC" bash tools/contracts/run.sh > "$WORK/contracts.log" 2>&1; then
    ok
    tail -2 "$WORK/contracts.log" | sed 's/^/   /' || true
else
    bad "tools/contracts/run.sh failed (see .test-work/contracts.log)"
    grep -E 'FAIL|seed' "$WORK/contracts.log" | head -10 | sed 's/^/   /' || true
fi

echo "== 156. H.264 encoder: every clip decoded by ffmpeg is bit-identical to the encoder's own picture (tools/h264enc/check.sh, tools/cast/check.sh) =="
if ! command -v ffmpeg >/dev/null 2>&1 || ! python3 -c 'import PIL' 2>/dev/null; then
    ok
    echo "   SKIP (ffmpeg or python3-pil missing)"
elif FIRNC="$FIRNC" bash tools/h264enc/check.sh > "$WORK/h264enc.log" 2>&1 && FIRNC="$FIRNC" bash tools/cast/check.sh >> "$WORK/h264enc.log" 2>&1; then
    ok
    tail -2 "$WORK/h264enc.log" | sed 's/^/   /'
else
    bad "tools/h264enc/check.sh or tools/cast/check.sh failed (see .test-work/h264enc.log)"
    tail -12 "$WORK/h264enc.log" | sed 's/^/   /' || true
fi

echo "== 157. deskstream.dll: builds, header compiles as C, exports and error texts under Wine (tools/deskstream/run.sh, docs/DESKSTREAM.md); WASAPI through plat.com (tools/audio/wasapi/run.sh) =="
if FIRNC="$FIRNC" bash tools/deskstream/run.sh > "$WORK/deskstream.log" 2>&1 && FIRNC="$FIRNC" bash tools/audio/wasapi/run.sh >> "$WORK/deskstream.log" 2>&1; then
    ok
    grep -E '^(SKIP|abi ok|wasapi:)' "$WORK/deskstream.log" | sed 's/^/   /' || true
else
    bad "tools/deskstream/run.sh or tools/audio/wasapi/run.sh failed (see .test-work/deskstream.log)"
    tail -12 "$WORK/deskstream.log" | sed 's/^/   /' || true
fi

echo "== 158. Opus encoder against libopus, the live sound programs build (tools/audio/opusenc/run.sh, docs/AUDIO.md) =="
if FIRNC="$FIRNC" bash tools/audio/opusenc/run.sh > "$WORK/opusenc.log" 2>&1; then
    ok
    tail -1 "$WORK/opusenc.log" | sed 's/^/   /'
else
    bad "tools/audio/opusenc/run.sh failed (see .test-work/opusenc.log)"
fi

echo "== 159. lib/hdl: generated Verilog simulated against a C++ reference (tools/hdl/run.sh, lib/hdl/README.md) =="
if FIRNC="$FIRNC" bash tools/hdl/run.sh > "$WORK/hdl.log" 2>&1; then
    ok
    tail -1 "$WORK/hdl.log" | sed 's/^/   /'
else
    bad "tools/hdl/run.sh failed (see .test-work/hdl.log)"
    tail -12 "$WORK/hdl.log" | sed 's/^/   /' || true
fi

TOTAL=$((PASS + FAIL))
echo
if [ "$FAIL" -eq 0 ]; then
    echo "PASS $PASS/$TOTAL"
    exit 0
else
    echo "FAIL $FAIL/$TOTAL failed:"
    printf "%b\n" "$FAILED"
    exit 1
fi
