# GPU compute (Vulkan)

One way to compute on any GPU: `lib/gpu/compute` on top of the Vulkan layer the renderers already use. Same code on Windows and Linux,
Nvidia, Intel, AMD and Mesa's CPU device (lavapipe). `lib/cuda` (docs/CUDA.md) stays until its users have moved.

## Using a kernel
See the head of `vk_compute.fi`. Order: `gpu_open` -> `storage_new` / `upload` -> `kernel_new` -> `kernel_bind` -> `begin`, `dispatch`, `barrier`,
`finish` -> `download`. `finish` waits for the fence. Record many dispatches per `finish`: one submit costs more than a small kernel.

Optional device features (`gpu.vk_feat`: integer dot product, int8, half float, 8/16-bit storage) are requested with `gpu_open`; `g.v.have` says
what the device granted. They need Vulkan 1.3. A device opened without features stays a plain Vulkan 1.0 device, as the renderers use it.

## Kernels from Firn functions
`firnc --emit=spirv kernel.fi -o kernel.spv` turns a `#[compute(N)]` function into the same kind of module `kernel_new` takes; the
function also runs on the CPU. Subset and signature: `compiler/src/spirv/README.md`. `spvgen` below stays for what the subset
lacks (integer dot product, wide loads).

## Writing a kernel with the builder
`spvgen.fi` builds SPIR-V 1.3 directly (see `saxpy_kernel.fi`, 15 lines). Rules:
- every value is an id; mutable values are `local` / `get` / `set`; control flow is `loop_begin` / `loop_end` and `if_begin` / `if_end`
- types: U32, I32, F32, BOOL, U32X4 (wide loads). Buffers are arrays of one of them, push constants are 32-bit words
- `exact` keeps a float result from being fused with the next operation; needed for bit-equal results with the CPU
- the builder does not type check. Add the kernel to `tools/gpu/compute/check.fi`, its `run.sh` runs spirv-val
- without a GPU: `gpu.spirv` (docs/SPIRV.md) runs a kernel one invocation at a time, `spv_new_storage` gives the buffers a length

Not there yet: shared memory and barriers inside a work group, subgroup operations,
8/16-bit types in the builder, cooperative matrices.

## Ternary matrix x vector
Weights -1 / 0 / +1 in 2 bits, int8 activations, f32 result. Two choices decide the speed:
- the bit order lets a shift and a mask turn four weights into one operand of the 4x8 bit dot product, weights are never unpacked to memory
- 32 rows are interleaved, so the 32 lanes of a hardware thread read one contiguous 128-octet block and no reduction step is needed

Then memory latency is the limit for matrices of LLM size, not arithmetic: 16 weight loads in flight per row instead of 4 took 4096 x 4096
from 31 to 24 us.

RTX 3060, 28.12.2026, Gweights/s, median of 18 runs per side, alternating, desktop in use. llama.cpp b13759, Vulkan, TQ2_0, driven through
ggml with the same graph shape (N products, each waits for the previous). llama.cpp takes f32 activations and one scale per 256 weights, the Firn
kernel int8 activations and one scale per matrix, so the inputs are not identical.

| rows x cols | Firn | llama.cpp | ratio |
|---|---|---|---|
| 1024 x 4096 | 338 | 391 | 0.86 |
| 2560 x 6912 | 514 | 490 | 1.05 |
| 4096 x 4096 | 678 | 478 | 1.42 |
| 8192 x 2048 | 818 | 429 | 1.91 |
| 32768 x 8192 | 980 | 367 | 2.67 |
| 131072 x 8192 | 1086 | 369 | 2.94 |

Few rows leave most of the GPU idle, because one row is one invocation. Splitting long rows over several invocations is the next step there.
