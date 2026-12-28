# tools/check

Gate of `firnc check` (docs/CHECK.md). Entry point: `bash tools/check/run.sh`.

- `neg_identity.sh` - every program of tests/neg through `check` and through a build.
- `random_edits.py` - random edits of lib/ modules (bodies, signatures, generics, imports), warm against cold; 300 rounds in the gate.
- `../cache/random_builds.py` - random edits, cached build against `--no-cache`, byte for byte; 40 rounds in the gate.
- `../cache/run_edits.sh` - directed edits (signatures, constants, includes).
