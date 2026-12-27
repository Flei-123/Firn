#!/usr/bin/env bash
# Proof that a bundle never calls a red program green: a small tree of its own with
# programs that have to pass and programs that have to be handed back.
# Usage: gate.sh   (env: FIRNC)
set -uo pipefail
cd "$(dirname "$0")/../../.."
ROOT=$PWD
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc} FIRNLIB=$ROOT/lib
TREE=$(mktemp -d)
export XDG_CACHE_HOME=$TREE/cache
trap 'rm -rf "$TREE"' EXIT
mkdir "$TREE/tests"
ln -s "$ROOT/tools" "$ROOT/lib" "$TREE"

program() {   # $1 = name, $2 = green | back, stdin = text
    cat > "$TREE/tests/$1.fi"
    echo "tests/$1.fi" >> "$TREE/all"
    [ "$2" = green ] || echo "tests/$1.fi" >> "$TREE/expected"
}

program exit_code green <<< $'// expect_exit: 7\nfn main() -> i32 { return 7 }'
program output green <<< $'// expect_out: hello\nfn main() -> i32 {\n    print("hello\\n")\n    return 0\n}'
program same_helper_a green <<< $'// expect_exit: 1\nfn helper() -> i32 { return 1 }\nfn main() -> i32 { return helper() }'
program same_helper_b green <<< $'// expect_exit: 2\nfn helper() -> i32 { return 2 }\nfn main() -> i32 { return helper() }'
names=$'struct P { x: i32 }\nenum Kind { Dot(P) }\ngc class Node { v: i32 }\nfn pick[T](x: T) -> i32 { return 1 }\nfn main() -> i32 {\n    let k = Kind::Dot(P { x: 2 })\n    match k { Kind::Dot(p) => { return p.x + pick[i32](0) } }\n}'
program same_names_a green <<< $'// expect_exit: 3\n'"$names"
program same_names_b green <<< $'// expect_exit: 3\n'"$names"
program local_over_generic green <<< $'// expect_exit: 5\nfn main() -> i32 {\n    let pick: [i32; 2] = [5, 5]\n    let k: usize = 1\n    return pick[k]\n}'
program start_block green <<< $'// expect_exit: 1\nimport std.rt\nfn main(start: u64) -> i32 { return rt.arg_count(start) as i32 }'
program wrong_exit back <<< $'// expect_exit: 3\nfn main() -> i32 { return 4 }'
program wrong_output back <<< $'// expect_out: right\nfn main() -> i32 {\n    print("wrong\\n")\n    return 0\n}'
program no_build back <<< $'// expect_exit: 0\nfn main() -> i32 { return missing }'
program panics back <<< $'// expect_exit: 0\nfn main() -> i32 {\n    let a: [i32; 2] = [1, 2]\n    var i: usize = 0\n    while i < 3 { if a[i] == 9 { return 1 }\n        i = i + 1 }\n    return 0\n}'
program hangs back <<< $'// expect_exit: 0\nfn main() -> i32 {\n    var i: i32 = 0\n    while i < 2 { i = i ^ 1 }\n    return 0\n}'
program hook green <<< $'// expect_exit: 0\nfn __thread_work(kind: u64, arg: u64) -> u64 { return 0 }\nfn main() -> i32 { return 0 }'
program own_flags back <<< $'// expect_exit: 0\ncomptime { }\nfn main() -> i32 { return 0 }'

status=0
for levels in devfast "opt noopt safe"; do
    # release-fast checks no index, but the other two levels still have to catch the panic.
    TEST_LEVELS=$levels BUNDLE_CASE_TIMEOUT=5 bash "$TREE/tools/testcases/bundle/run.sh" < "$TREE/all" > "$TREE/handed_back"
    if diff <(sort "$TREE/expected") "$TREE/handed_back" > "$TREE/diff"; then
        echo "  ok: $levels"
    else
        echo "RED bundle:$levels"
        sed 's/^/    /' "$TREE/diff"
        status=1
    fi
done
[ "$status" -eq 0 ] && echo "BUNDLE GATE PASS"
exit "$status"
