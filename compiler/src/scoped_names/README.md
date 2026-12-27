# scoped_names

Purpose: module scope for enum, generic, `gc class`, interface and error set
names, which the compiler keeps in program wide tables. Runs on the token
streams before parsing.

Entry point: `apply`, called by `modules::build_program`. The parser asks
`is_local_value` before it reads `name[..]` as a generic instance.

Twin in stage 1: `lib/firnc1/scopednames.fi` + `scopedroles.fi`.

Tests: `tests/7850_module_same_names.fi`, `tests/7851_module_locals_before_generics.fi`.
