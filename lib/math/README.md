# lib/math

Include libraries (no module frame of their own), used by `std.math`, `std.core` and `std.num`.

- `core_math.fi`: integer and float mathematics.
- `core_intbits.fi`: leading zeros, bit length, upper half of a 64x64 product.

After a change run `python3 tools/strlib/expand.py --all`.
Tests: `tests/8480_mulhi_clz.fi`, gate `tools/hygiene/check.sh` (generated files current).
