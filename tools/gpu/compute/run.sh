#!/usr/bin/env bash
# tools/gpu/compute/run.sh -- compute kernels of lib/gpu/compute (docs/GPU-COMPUTE.md):
#   1. spirv-val accepts every kernel the builder writes (Vulkan 1.3 rules)
#   2. the kernels on Mesa lavapipe give the same bits as the CPU
#   3. check.fi and bench.fi build for Windows (run by hand on a real GPU, see README.md)
# Missing spirv-val / lavapipe is SKIP. Usage: bash tools/gpu/compute/run.sh [firnc]
set -u
cd "$(dirname "$0")/../../.."
FIRNC=${1:-${FIRNC:-compiler/target/release/firnc}}
export FIRNLIB="$(pwd)/lib"
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
fail=0

"$FIRNC" -o "$D/check" tools/gpu/compute/check.fi || { echo "   FAIL: compile check.fi"; exit 1; }
"$D/check" dump "$D" >/dev/null || { echo "   FAIL: check dump"; exit 1; }
if command -v spirv-val >/dev/null 2>&1; then
    for spv in "$D"/*.spv; do
        if spirv-val --target-env vulkan1.3 "$spv"; then echo "   ok:   spirv-val $(basename "$spv")"
        else echo "   FAIL: spirv-val $(basename "$spv")"; fail=1; fi
    done
else
    echo "   SKIP: no spirv-val"
fi

ICD=$(ls /usr/share/vulkan/icd.d/lvp_icd*.json 2>/dev/null | head -1)
if [ -n "$ICD" ]; then
    VK_ICD_FILENAMES="$ICD" timeout 120 "$D/check" | sed 's/^FAIL/FAIL:/; s/^/   /'; rc=${PIPESTATUS[0]}
    if [ "$rc" -eq 0 ]; then echo "   ok:   lavapipe equals the CPU"; else echo "   FAIL: check exit $rc"; fail=1; fi
else
    echo "   SKIP: no lavapipe"
fi

for p in check bench; do
    if "$FIRNC" --target=x86_64-windows -o "$D/$p.exe" "tools/gpu/compute/$p.fi"; then echo "   ok:   $p.exe builds"
    else echo "   FAIL: $p.fi for Windows"; fail=1; fi
done
exit $fail
