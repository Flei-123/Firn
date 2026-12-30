#!/usr/bin/env bash
# Gate for `firnc --emit=spirv`: the kernels validate, run bit-equal with the CPU, and unsupported code is refused.
# Usage: bash tools/spirv/run.sh   (FIRNC=<stage 0 compiler>)
set -u
cd "$(dirname "$0")/../.." || exit 1
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB=${FIRNLIB:-$PWD/lib}
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
fail=0

for k in tools/spirv/kernels/*.fi; do
    name=$(basename "$k" .fi)
    if ! "$FIRNC" --emit=spirv "$k" -o "$D/$name.spv"; then
        echo "   FAIL: compile $name"; fail=1; continue
    fi
    if ! command -v spirv-val >/dev/null; then echo "   skip: spirv-val not installed"
    elif spirv-val --target-env vulkan1.1 "$D/$name.spv"; then echo "   ok:   spirv-val $name"
    else echo "   FAIL: spirv-val $name"; fail=1; fi
done

if "$FIRNC" tools/spirv/check.fi -o "$D/check"; then
    "$D/check" "$D" | sed 's/^/   /'
    [ "${PIPESTATUS[0]}" -eq 0 ] || fail=1
else
    echo "   FAIL: compile check.fi"; fail=1
fi

for bad in tools/spirv/refused/*.fi; do
    want=$(sed -n 's|^// expect_error: ||p' "$bad")
    if "$FIRNC" --emit=spirv "$bad" -o "$D/bad.spv" 2>"$D/err"; then
        echo "   FAIL: accepted $bad"; fail=1
    elif grep -qF "$want" "$D/err"; then echo "   ok:   refused $(basename "$bad" .fi)"
    else echo "   FAIL: $bad: other message"; cat "$D/err"; fail=1; fi
done
exit $fail
