# compiler/src/macros

`macro name(p: expr, b: block) { .. }`: a token pass after lexing (`decl.rs`
reads and removes the declarations, `splice.rs` expands the calls). Caller:
`lexer::lex_file`, followed by `reflect.rs` (`comptime for` over fields).
firnc1 twins: `lib/firnc1/macro*.fi`. Tests: `tests/7902_macro_decl.fi`,
`tests/neg/macro_arguments.fi`, probe `macro_rules`.
