# tests/modules/shadow

User modules named like std modules (`io`, `str`, `vec`, `fmt`, `rt`, `mem`), each
exporting items that also exist in the std module of that name (`write`, `print_line`).

Used by `tests/6970_user_modules_named_like_std.fi` (r1395b): the program must build and run
with firnc0 and firnc1 although generated code (print, f-strings, string methods) pulls
`std.io` in implicitly. Module identity lives in `compiler/src/module_names.rs` and
`lib/firnc1/modnames.fi`.
