# tools/contracts

Gate for `requires` / `ensures` / `#[no_panic]` (docs/CONTRACTS.md), run by `test.sh`.

- `run.sh` — cache test (a changed contract, warm against cold) and the differential test.
- `fuzz.py` — random programs; a proven condition that is false at run time makes it red.
  `CONTRACT_FUZZ_PROGRAMS` sets the count.

The language tests are `tests/782*.fi`, `tests/783*.fi` and `tests/neg/784*.fi`.

`twin.sh` (called by `run.sh`) compares firnc0 with firnc1 on every contract
program; `twin_gaps.txt` is the list of known deviations.
