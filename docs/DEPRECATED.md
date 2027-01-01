# Deprecated parts of Firn

The process is in `docs/STABILITY.md`, "Deprecation process": announce, warn, wait, remove only in a new edition.

## The attribute

```
#[deprecated("use parse_checked")]
fn parse_old(s: str) -> i64 { ... }

#[deprecated]
fn unused_helper() { ... }
```

- It stands in front of `fn`, also in front of a method of an `impl` block and in front of a generic function. In front of anything else it is an error.
- Each place that uses the function (call, method call, function value) warns once:
  `file.fi:3:14: warning: 'parse_old' is deprecated: use parse_checked`. Methods read `Type.method`, instances of a generic function `name.T`.
- A warning never changes the exit code. Both compilers print the same line.
- Silent: uses inside another deprecated function, and uses in files that are not the program's own (the library and dependency packages; their authors see the warning when they build their own package).
- A build that warned is not stored in the build cache, so the warning appears again next time.
- Not covered yet: structs, enums, fields, constants and calls through an interface value.

## The list

One row per deprecated item of the stable surface: what, since which release, what to use instead. An item stays at least 2 MINOR releases and 12 months after its row is added.

| item | since | instead |
|---|---|---|
| `u64_bitlen` in `std.num`, `std.core` | 0.1.0 | `bit_length` (also in `std.math`) |
| `mul64` in `std.num`, `std.core` | 0.1.0 | `mul_hi` for the upper half, `a *% b` for the lower one |
