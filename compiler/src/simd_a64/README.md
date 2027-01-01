# simd_a64

Parts of the NEON code generator (`../simd_a64.rs`, their only caller).
`sums.rs`: `psadbw`, `pmaddwd`, `pmaddubsw` as instruction sequences.
Tests: `tests/7811_simd_sums.fi` under qemu-aarch64.
