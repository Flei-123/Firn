# tools/spirv

Gate of `firnc --emit=spirv` (compiler/src/spirv): `bash tools/spirv/run.sh`.

- `kernels/`: compiled to SPIR-V, checked with `spirv-val`
- `check.fi`: runs them in `gpu.spirv` and on the CPU, every buffer word must be equal
- `refused/`: programs that must be rejected with the message in their `expect_error` line
