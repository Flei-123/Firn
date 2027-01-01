# codegen_wasm

Parts of the WebAssembly code generator (`../codegen_wasm.rs`, their only caller).
`sums.rs`: `psadbw` and `pmaddubsw` out of WebAssembly SIMD.
`wide_mul.rs`: `__mulhi64` out of four 32 bit products.
Tests for the latter: `tests/8480_mulhi_clz.fi`.
Tests: `tests/7811_simd_sums.fi` with `--target=wasm32-browser` under `tools/wasm/run.mjs`.
