# tools/contracts

Gate for `requires` / `ensures` / `#[no_panic]` (docs/CONTRACTS.md), run by `test.sh`.

- `run.sh` — cache test (a changed contract, warm against cold) and the differential test.
- `fuzz.py` — random programs built by both compilers, normally and with every
  check kept; red on a wrong proof or a disagreement. `CONTRACT_FUZZ_PROGRAMS`
  sets the count.

The language tests are `tests/782*.fi`, `tests/783*.fi` and `tests/neg/784*.fi`.

`twin.sh` (called by `run.sh`) compares firnc0 with firnc1 on every contract
program, and each of them with its proven checks kept; `twin_gaps.txt` is the
list of known deviations (empty).
