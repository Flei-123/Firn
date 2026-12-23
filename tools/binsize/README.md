# tools/binsize

Gate for the binary size: library code nobody calls must not reach the image
(`compiler/src/prune.rs`) and panic texts are stored once (`compiler/src/panic_table.rs`).

- `check.sh`: builds `main.fi` for three targets, checks size limits and dead names, and that an idle collector is not set up. Called by `test.sh`.
- Related: `tools/script_port/prune_check.sh` (behaviour with and without pruning), `tools/prune_compare.sh` (firnc1 = firnc0).
