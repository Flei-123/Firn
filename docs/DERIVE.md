# derive

`#[derive(Debug, Eq, Ord, Hash, Clone, Default, Json)]` in front of a `struct` or `enum` writes the `impl` block for you.

Implementation: a text pass in the lexer entry, firnc0 `compiler/src/derive/`, firnc1 `lib/firnc1/derive*.fi` (hook `lex_derive` in `lexer.fi`), same generated text. The attribute is blanked out, the generated `impl` is inserted on the SAME line right after the closing `}` (line numbers of the rest of the file stay), and `import std.derive;` is added when the file does not import it. No macro system: the output is ordinary source that the normal checker sees, so every error is an ordinary error on the line of the declaration.

| Derive | Generates | Needs from each field |
|---|---|---|
| `Debug` | `fn debug(*self) -> str`, text `Name { a: 1, b: "x" }`, enums `Var(1, 2)` | `debug()` (interface `Debug` in `std.derive`: ints, floats, bool; `str` handled directly) |
| `Eq` | `fn eq(*self, o: T) -> bool` (so `a == b` works on structs) | `==` |
| `Ord` | `fn cmp(*self, o: T) -> i64` (so `a < b` works on structs), enums compare variant index first | `<` `>` (str, bool handled directly) |
| `Hash` | `fn hash(*self) -> u64` | `hash()` (interface `Hash`: ints, bool; `str` directly; no floats) |
| `Clone` | `fn clone(*self) -> T` | `clone()` (interface `Clone`: ints, floats, bool; `str` copied) |
| `Json` | `fn to_json(*self) -> str`: structs `{"a":1,"b":"x"}`, enums `"Unit"` or `{"Var":[1,2]}` (both compilers) | `to_json()` (interface `Serialize` in `std.derive`: ints, floats, bool; `str` escaped directly) |
| `Default` | `Name.default()` and the free function `default_Name() -> Name` | ints, floats, bool, `str`, `Vec[X]`, or a type with its own `default_Type()` |

Rules and limits:
- `Eq` and `Hash` together make a type usable as a `Map`/`Set` key (`Map[Point, i32]`); tuples of such types are keys without a derive.
- A field without the method gives `type 'Inner' has no method 'debug'` (derive `Debug` on `Inner` too).
- Unknown name: `unknown derive 'Debog', known: ...`; wrong target: `derive attribute must stand before a struct or an enum`.
- Generic structs work (`#[derive(Debug, Eq, Clone)] struct Pair[A, B]`), every instance is checked as usual.
- Generic enums work (`#[derive(Debug, Eq, Ord, Hash, Clone, Json)] enum Opt[T] { Some(T), None }`): the `impl Opt[T]` is a method template, every used instance is expanded and checked, so each type argument must support the derived method (`Opt[bool]` fails with `Ord`, `str` has no `debug()` method as a type argument). `Default` works on non-generic structs only. Since 20.11.2026; the refusal golden `tests/stable/neg/derive_generic_enum.fi` was replaced by the positive golden `tests/stable/6796_derive_generic_enum.fi` (additive, see `docs/STABILITY.md`).
- The derive attribute must start its line and stand on one line.
- `Debug` allocates through the GC: call `gc_init()` first.
- Operators `<` `>` work on structs only (operators.rs); on enums call `a.cmp(b)`.
- firnc1 supports every derive on structs and enums (`tests/6771_derive_core.fi`, `tests/6784_derive_json.fi`, `tests/6796_derive_generic_enum.fi` run under both compilers).
- `Json` writes text through `std.derive`. A non-generic struct whose fields are integers, floats, `bool`, `str` or such structs of the same file also gets `T.from_json(str) -> derive_read.JsonReadError!T` (`std.derive_read`, on `std.json`). Enums, generic structs, `Vec` and array fields are not read back.

Tests: `tests/6771_derive_core.fi` (firnc0, all derives), `tests/6772_derive_struct_enum_basic.fi` (both compilers), `tests/diff/derive_basic.fi`, `tests/diff/neg_derive_*.fi`, `tests/neg/derive_*.fi`.
