# tools/aarch64/icount

Executed aarch64 instructions of Firn against `gcc -O2`, counted exactly by a qemu plugin (`icount.c`). A proxy: it says
nothing about caches, branch prediction or how many instructions a phone runs per cycle.

    OUT=$(mktemp -d) bash tools/aarch64/icount/run.sh                       # all pairs of bench/firn_vs_c
    NAMES="fib qsort" LEVEL=release-safe OUT=<dir> bash tools/aarch64/icount/run.sh

The hottest blocks of one program: `qemu-aarch64 -plugin <dir>/icount.so,top=20 -d plugin <binary>`.
Results: `docs/BENCHMARKS.md`, section 10. Correctness is a different gate: `tools/aarch64/run.sh`.
