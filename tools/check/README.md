# tools/check

Gate of `firnc check` (docs/CHECK.md). Entry point: `bash tools/check/run.sh`.

- `neg_identity.sh` - every program of tests/neg through `check` and through a build.
- `random_edits.py` - random edits of lib/ modules (bodies, signatures, generics, imports), warm against cold; 300 rounds in the gate.
- `../cache/random_builds.py` - random edits, cached build against `--no-cache`, byte for byte; 40 rounds in the gate.
- `../cache/run_edits.sh` - directed edits (signatures, constants, includes).
- `scale_gate.sh` / `scale_gate.py` - after one changed line, 8 and 32 modules check and translate the same number of
  functions; a variable the compiler does not read keeps the cache key.
