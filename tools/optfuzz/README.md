# tools/optfuzz

Differential test of the optimizer and the code generators: random programs have to print the same,
panic with the same message and exit with the same code at every build level.

- `gen.py <seed>`: one program, reproducible from its seed.
- `run.sh [count] [first seed]`: the comparison against `--no-opt`: no optimizer pass, no register allocation.

Run it after a change to a pass or to `regalloc/`: `bash tools/optfuzz/run.sh 300`; with `TARGET=aarch64-linux` for
the passes both machines share and for `regalloc_a64/`. Even seeds add volatile accesses and inline assembler.
To look at a finding, write the program with `gen.py` (same environment), then switch passes off one by one
(`FIRN_NO_...` in `opt.rs`).
