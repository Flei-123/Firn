# lib/gpu/compute

Compute kernels on Vulkan, written in Firn. Guide and numbers: docs/GPU-COMPUTE.md.

| file | purpose |
|---|---|
| `vk_compute.fi` | device, storage buffers, upload / download, pipelines, dispatch, fence (on top of `gpu.vk`, `vk_mem`, `vk_desc`, `vk_frame`) |
| `spvgen.fi` | builder: kernels as SPIR-V, no shader compiler |
| `saxpy_kernel.fi` | `y = a * x + y`, the smallest example |
| `ternary_mv.fi` | matrix x vector with 2-bit weights and int8 activations |
| `ternary_ref.fi` | CPU reference and test data for it |

Tests: `tests/7880_gpu_spvgen_saxpy.fi`, `tests/7881_gpu_ternary_mv.fi` (SPIR-V interpreter), `tools/gpu/compute/run.sh` (spirv-val, lavapipe).
