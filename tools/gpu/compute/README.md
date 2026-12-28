# tools/gpu/compute

Checks and speed of the Vulkan compute kernels in `lib/gpu/compute` (docs/GPU-COMPUTE.md).

- `run.sh`: the gate (test.sh section 126b): spirv-val, lavapipe against the CPU, Windows builds.
- `check.fi`: all kernels on the device of this machine, bit-equal with the CPU. `check dump DIR` writes the `.spv` files.
- `bench.fi`: `bench ROWS COLS REPS`, speed of the ternary kernel in Gweights/s.

On a real GPU: build with `--opt-level=release-fast --target=x86_64-windows`, copy both `.exe` files, run `check.exe` first.
