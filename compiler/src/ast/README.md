# compiler/src/ast

Submodules of `../ast.rs` (the syntax tree).

* `walk.rs`: direct sub-expressions of an expression, read-only and mutable. Used by `refparam`,
  `borrowcheck`, `closure_escape` and `optresolve`; new tree walkers build on it instead of
  matching `ExprKind` again.

Tests: covered by `cargo test` and the language tests of the passes above.
