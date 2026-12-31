#!/usr/bin/env bash
# Gate `effects`: `needs` / `assumes` in both compilers (docs/EFFECTS.md).
# Every tests/neg/*_effects_*.fi must be refused with the same words by firnc0
# and firnc1, tests/*_effects_*.fi must run, and the negative controls must
# change the verdict.
# Usage: run.sh   (env: FIRNC, FIRNC1)
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
export FIRNLIB=$ROOT/lib
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT

FC1=${FIRNC1:-$D/firnc1}
if [ ! -x "$FC1" ]; then
    "$FIRNC" bin/firnc1.fi -o "$FC1" || { echo "RED effects: firnc1 does not build"; exit 1; }
fi

status=0
red() { echo "RED effects: $*"; status=1; }

# The diagnostics without the lines only one of the compilers adds.
diagnose() { # $1 = compiler, rest = arguments; sets RC and prints the messages
    local cc=$1
    shift
    "$cc" "$@" -o "$D/out" > "$D/raw" 2>&1
    RC=$?
    grep -vE 'stage 1 prints no details|errors? found$' "$D/raw"
}

refused_alike() { # $1 = file, $2 = expected message, rest = flags
    local file=$1 want=$2
    shift 2
    diagnose "$FIRNC" "$@" "$file" > "$D/c0"
    [ "$RC" -ne 0 ] || red "$file: firnc0 accepts it"
    diagnose "$FC1" "$@" "$file" > "$D/c1"
    [ "$RC" -ne 0 ] || red "$file: firnc1 accepts it"
    grep -qF -- "$want" "$D/c0" || red "$file: expected '$want'"
    diff "$D/c0" "$D/c1" > "$D/diff" || { red "$file: the compilers differ"; head -10 "$D/diff"; }
}

accepted() { # $1 = file, rest = flags
    local file=$1 cc
    shift
    for cc in "$FIRNC" "$FC1"; do
        diagnose "$cc" "$@" "$file" > "$D/msg"
        [ "$RC" -eq 0 ] || { red "$file: refused by $(basename "$cc")"; head -10 "$D/msg"; }
    done
}

refused=0
for f in tests/neg/*_effects_*.fi; do
    want=$(sed -n '1s|^// expect_error: [0-9]*:[0-9]* ||p' "$f")
    refused_alike "$f" "$want"
    refused=$((refused + 1))
done
[ "$refused" -ge 20 ] || red "only $refused negative cases found"

for f in tests/*_effects_*.fi; do
    for cc in "$FIRNC" "$FC1"; do
        "$cc" "$f" -o "$D/prog" > "$D/msg" 2>&1 || { red "$f: does not build"; head -10 "$D/msg"; continue; }
        [ "$("$D/prog")" = ok ] || red "$f: wrong output"
    done
done

# Negative control: the same body without the promise is nobody's error.
sed 's/ needs nothing//' tests/neg/7930_effects_fs.fi > "$D/unchecked.fi"
accepted "$D/unchecked.fi"

printf 'export { load, pick, kept }\n\nfn load() -> i64 { return 1 }\nfn pick[T](x: T) -> T { return x }\nfn kept() -> i64 needs nothing { return 2 }\nfn private_one() { }\n' > "$D/api.fi"
printf 'import api\n\nfn main() -> i32 {\n    let a = api.load() + api.pick[i64](1)\n    return 0\n}\n' > "$D/app.fi"
accepted "$D/app.fi"
refused_alike "$D/app.fi" "exported function 'load' has no" --require-needs
grep -qF "exported function 'pick' has no" "$D/c0" || red "--require-needs misses generic functions"
grep -qE "function '(kept|private_one)'" "$D/c0" && red "--require-needs asks too much"

# An edit that changes the set of a callee must reach the unchanged caller.
mkdir "$D/edit"
printf 'fn work(x: i64) -> i64 { return x + 1 }\n' > "$D/edit/helper.fi"
printf 'import helper\n\nfn f() -> i64 needs nothing { return helper.work(1) }\n\nfn main() -> i32 { return 0 }\n' > "$D/edit/main.fi"
recheck() { (cd "$D/edit" && FIRN_CACHE_DIR="$D/cache" "$FIRNC" check main.fi > "$D/msg" 2>&1); }
recheck && recheck || red "the program does not pass before the edit"
printf 'import std.io\n\nfn work(x: i64) -> i64 {\n    io.print_line("x")\n    return x + 1\n}\n' > "$D/edit/helper.fi"
recheck && red "a warm check misses the changed set of a callee"
grep -qF 'also touches `console`' "$D/msg" || red "the warm check does not name the new resource"

# And the other way round: the state of a program without clauses must not lose
# the `assumes` of std once a clause appears.
printf 'import std.env\n\nfn home() -> str { return env.get("HOME") }\n\nfn main() -> i32 { return 0 }\n' > "$D/edit/main.fi"
recheck && recheck || red "a program without clauses does not pass"
sed -i 's/-> str {/-> str needs env {/' "$D/edit/main.fi"
recheck || { red "a clause added to a warm program is judged wrongly"; head -8 "$D/msg"; }

"$FIRNC" --diag=json tests/neg/7930_effects_fs.fi -o "$D/out" > "$D/json" 2>&1
grep -qF '"text":"needs fs"' "$D/json" || red "--diag=json carries no edit"

[ "$status" -eq 0 ] && echo "effects: $refused refusals identical, positive programs run"
exit "$status"
