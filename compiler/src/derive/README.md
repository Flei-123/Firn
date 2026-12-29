# compiler/src/derive

`#[derive(..)]` as a source text expansion: `decl.rs` reads the declaration,
`emit.rs` / `emit_enum.rs` write the methods, `read.rs` writes `from_json`
(`Json`, runtime `lib/std/derive_read.fi`). Caller: `lexer::lex_file`. firnc1
twins: `lib/firnc1/derive*.fi`. Tests: `tests/67*_derive_*.fi`,
`tests/7903_derive_from_json.fi`, `tests/neg/derive_*.fi`.
