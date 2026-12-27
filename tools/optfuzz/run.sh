#!/usr/bin/env bash
# Random programs at four build levels: `dev` runs no optimizer pass and says what is right.
# usage: tools/optfuzz/run.sh [count] [first seed]     FIRNC=<compiler>  FIRNLIB=<lib>
#        TARGET=aarch64-linux builds for that machine and runs the programs under its emulator
set -u
cd "$(dirname "$0")/../.."
COUNT=${1:-200} FIRST=${2:-1}
FIRNC=${FIRNC:-compiler/target/release/firnc}
TARGET=${TARGET:-x86_64-linux}
emulator=""
[ "$TARGET" = x86_64-linux ] || emulator=qemu-${TARGET%-linux}
export FIRNLIB=${FIRNLIB:-$PWD/lib}
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT

outcome() { # <level> : what the program printed, its panic message and its exit code
    # The generated programs use raw pointers freely; the unsafe audit is not under test here.
    timeout 60 "$FIRNC" --unsafe=off --target="$TARGET" --opt-level="$1" "$D/p.fi" -o "$D/x" > "$D/build" 2>&1 || { echo "no build: $(head -3 "$D/build")"; return; }
    timeout 20 $emulator "$D/x" 2>&1; echo "exit $?"
}

bad=0 panics=0
for ((seed = FIRST; seed < FIRST + COUNT; seed++)); do
    python3 -I tools/optfuzz/gen.py "$seed" > "$D/p.fi" || exit 2
    # The reference keeps MMIO functions on the base path, so FIRN_RA_MMIO=1 is compared with it.
    want=$(FIRN_RA_MMIO=0 outcome dev | tr -d '\0')
    # Four equal build failures would otherwise count as agreement.
    [[ $want == "no build"* ]] && { echo "NO BUILD seed=$seed: $want"; exit 2; }
    levels="dev-fast release-safe release-fast"
    # Without checks a program that should have panicked may do anything.
    [[ $want == *"exit 0" ]] || { levels="dev-fast release-safe"; panics=$((panics + 1)); }
    for level in $levels; do
        got=$(outcome "$level" | tr -d '\0')
        [ "$got" = "$want" ] || { bad=$((bad + 1)); echo "DIFF seed=$seed level=$level: $(tail -1 <<< "$want") / $(tail -1 <<< "$got")"; }
    done
done
echo "optfuzz: $COUNT programs ($panics of them panic), $bad differences"
[ "$bad" = 0 ]
