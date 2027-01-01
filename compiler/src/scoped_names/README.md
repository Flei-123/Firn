# scoped_names

Purpose: module scope for enum, generic, `gc class`, interface and error set
names, which the compiler keeps in program wide tables. Runs on the token
streams before parsing.

Entry points: `apply`, called by `modules::build_program`, and `rewrite_hole` for
f-string holes (`binding.rs` holds the per file table both use). The parser asks
`is_local_value` before it reads `name[..]` as a generic instance.

Twin in stage 1: `lib/firnc1/scopednames.fi` + `scopedroles.fi`.

Tests: `tests/7850_module_same_names.fi`, `tests/7851_module_locals_before_generics.fi`, `tests/7852_module_imported_name_wins.fi`.
