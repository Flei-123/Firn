# tools/chainperf

Gate for the cost of iterator chains: `bash tools/chainperf/run.sh` (part of `tools/gate/checks.list`, needs
valgrind and a built `compiler/target/release/firnc`).

- `chain.fi` against `hand.fi`: at most 120 % of the instructions (`CHAINPERF_MAX`); `--no-pass=closure-spec` is the
  negative control.
- `main` of the chain keeps no indirect call and no `next()` call.
- `none.fi`: `opt_none` allocates nothing.

The passes behind it are listed in `compiler/src/README.md`.
