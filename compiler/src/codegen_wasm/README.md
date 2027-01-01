# codegen_wasm

Parts of the WebAssembly code generator (`../codegen_wasm.rs`, their only caller).
`sums.rs`: `psadbw` and `pmaddubsw` out of WebAssembly SIMD.
Tests: `tests/7992_simd_sums.fi` with `--target=wasm32-browser` under `tools/wasm/run.mjs`.
