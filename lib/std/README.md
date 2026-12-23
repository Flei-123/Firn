# std -- the standard library

One module per topic, imported as `std.<name>` (or used as `name.member` without
an import). Callers: every program; the compiler's prelude loads `vec`, `map`,
`tostr` and the method modules on demand. After adding a module run
`sh tools/stdimport/gen.sh`, `bash tools/gen_libs_index.sh` and
`bash tools/stability/api_check.sh`.

Tests: `tests/*_std_*.fi`; many are generated from CPython by
`tools/libs_py_cross/`, which is the reference for behaviour.
