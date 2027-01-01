# lib/str

Include libraries behind the generated `lib/std/str.fi` and `lib/std/core.fi`
(`python3 tools/strlib/expand.py --all` after any change).

- `core_search.fi`: forward search (`find`, `find_ab`, `find_char`), used by `core_facade.fi`.
- The block-wise part exists twice: `search_blocks_swar.fi` for std.core (every target and the
  kernel profile, no vector intrinsics) and `search_blocks_simd.fi` for std.str.
- Tests: `tests/13*_str*.fi`, `tests/7990_std_str_search.fi`, `tests/8460_str_search_page_end.fi` (never reads past the end).
