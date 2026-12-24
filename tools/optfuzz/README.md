# tools/optfuzz

Differential test of the optimizer and the code generators: random programs have to print the same,
panic with the same message and exit with the same code at every build level.

- `gen.py <seed>`: one program, reproducible from its seed.
- `run.sh [count] [first seed]`: the comparison against `--opt-level=dev`, which runs no optimizer pass.

Run it after a change to a pass or to `regalloc/`: `bash tools/optfuzz/run.sh 300`; with `TARGET=aarch64-linux` for
the passes both machines share and for `regalloc_a64/`. After a change to the MMIO path also run it with
`FIRN_RA_MMIO=1`. To look at a finding, write the program with `gen.py` (same environment), then switch passes off
one by one (`FIRN_NO_...` in `opt.rs`).
