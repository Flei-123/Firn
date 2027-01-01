# lib/str

Include libraries behind the generated `lib/std/str.fi` and `lib/std/core.fi`
(`python3 tools/strlib/expand.py --all` after any change).

- `core_search.fi`: forward search (`find`, `find_ab`, `find_char`), used by `core_facade.fi`.
- Has to build for every target, both compilers and the kernel profile: no vector intrinsics.
- Tests: `tests/13*_str*.fi`, `tests/7990_std_str_search.fi`.
