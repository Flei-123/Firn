# tools/check

Gate of `firnc check` (docs/CHECK.md). Entry point: `bash tools/check/run.sh`.

- `neg_identity.sh` - every program of tests/neg through `check` and through a build.
- `random_edits.py` - random edits of lib/ modules, warm against cold.
- `../cache/run_edits.sh` - directed edits (signatures, constants, includes).
