# errors — error sets and error unions `E!T` (front end of firnc0)

Purpose: `error Name { .. }`, the type `E!T`, `try`, `catch`, the implicit conversion,
`Ok`/`Err` patterns, `{e}` and a `main` that returns an error.
Language: `docs/ERROR_UNIONS.md`. Twin in firnc1: `lib/firnc1/err*.fi`.

- `mod.rs` data model and registry
- `parse.rs` hooks of `parser.rs`
- `declare.rs` types, and the views through which `match`/`drop` see a set or union as an enum
- `check.rs` hooks of `sema.rs`
- `pattern.rs` `Ok`/`Err` patterns (hook of `match_check.rs`)
- `show.rs` type description for `f"{e}"` (read by `lib/std/errshow.fi`)
- `entry.rs` wrapper around `fn main() -> E!()` / `E!i32` (hook of `prelude.rs`)

A set without data stays `struct { __err: u32 }`; a set with data is a real enum whose tag is the code.
Lowering: `../lower_errors/`.

Tests: `tests/40*.fi`, `tests/41*.fi`, `tests/756*.fi`, `tests/neg/err_*.fi`, `tests/neg/757*.fi`,
`tools/langprobe/errors.probe`.
