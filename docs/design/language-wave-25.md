# Language wave 25: decisions

Decided on 24.12.2026. Goal: nothing that everyday programs need is missing, and code without `unsafe` cannot corrupt
memory. `tools/langprobe/*.probe` is the executable form of this page. Start: 9 of 118 probes work.

## Principles

1. One spelling per feature. A spelling from Rust, C#, Python or Go that does not exist gets an error naming the Firn one.
2. No lifetime syntax. The compiler derives from the function bodies what looks into what.
3. Every program of `tests/stable` keeps its meaning. Exceptions of this wave: `char` and `for c in text` (section 2),
   both recorded in `docs/STABILITY.md`.
4. Every feature works in both compilers (`firnc0`, `firnc1`) with the same messages, and in `profile kernel` / `--no-gc`
   unless its section says otherwise.
5. What is not used costs nothing: no change of code size or speed for programs without the feature.

## 1. Iteration

- `for x in e` takes a range, a fixed array, a `Vec` or view, a `str` (section 2), a value with
  `next(*mut self) -> Option[T]` (an iterator) or a value with `iter(*self)` that returns an iterator. Found by method
  name like the operators (`docs/OPERATORS.md`); no interface is required.
- `for k in m` walks the keys of `Map`, `Set`, `Dict`, `BMap`, `BSet` (matches `k in m`), `for (k, v) in m` walks pairs.
  The loop head unpacks every tuple: `for (i, x) in v.iter().enumerate()`.
- `interface Iterator { type Item; fn next(*mut self) -> Option[Item]; .. }` in `lib/std/iter.fi`. `impl Iterator for T`
  gives a type all adapters. Lazy adapters: `map filter take skip take_while skip_while enumerate zip chain step_by rev
  flat_map chunks windows`. Ends: `collect` (a `Vec`), `fold sum count min max any all find first last join each`.
- `v.iter()`, `m.iter()`, `s.chars()`, `s.bytes()` and a range in parentheses (`(0..10).step_by(5)`) start a chain.
  `v.map(f)` and `v.filter(f)` directly on a `Vec` stay eager and return a `Vec`.
- A chain that is consumed in the same function allocates nothing but the result of `collect`. Target: release-fast within
  1.2x of the hand-written loop (callgrind).

## 2. Text and characters

- `char` is a type of its own: 4 bytes, always a Unicode scalar value. A literal `'a'` still takes the integer type its
  context asks for (`u8`, `u32`, `i32`); without such a context it is a `char`.
- `c as u32` gives the code point, `u8 as char` is allowed, `u32 as char` is an error that names
  `char.from_u32(n) -> Option[char]`.
- `{c}`, `println(c)` and `c.to_str()` give the character. Methods: `is_digit is_alpha is_alnum is_space is_upper is_lower
  to_upper to_lower to_digit(radix) len_utf8`.
- `for c in s` over a `str` yields `char` (a broken sequence yields U+FFFD). `s.bytes()` yields `u8`,
  `s.char_at(i) -> Option[char]` counts characters.
- `println`, `print`, `eprintln` accept everything an f-string hole accepts.
- An f-string hole takes any expression: quotes, braces, nested f-strings. `{x:.2}` means `.2f` for a float, `{v:?}`
  prints `derive(Debug)` as `Point { x: 1, y: 2 }`.

## 3. Patterns

- The same patterns in `match`, `if let`, `while let`, `let .. else`, and (when they cannot fail) in `let` and `for` heads.
- Text (`"a" | "b"`), a name that binds, `name @ pattern`, guards (`x if x > 5 =>`), structs (`Point { x: 0, y }`,
  `Point { x, .. }`), nested payloads and tuples, sequences (`[]`, `[a]`, `[first, ..]`, `[first, ..rest]`, `[.., last]`)
  over arrays, `Vec` and views.
- An arm with a guard never counts for exhaustiveness. Text needs `_` or a name.
- `match r` with `r: &T` works without `*`.
- `let PATTERN = e else { .. }`: the `else` block must leave (`return`, `break`, `continue`, a call that never returns).
- Labels: `outer: for ..`, `outer: while ..`, `break outer`, `continue outer`.

## 4. Errors

- Variants carry data like enum variants: `error FileError { NotFound(str), Denied }`. A set without data keeps its
  representation and its machine code.
- `try e` passes an error on when the sets are equal, or wraps it when the set of the function has exactly one variant
  whose only payload is the other set (`error AppError { File(FileError) }`). Otherwise the message says which variant to add.
- Handlers: `catch value`, `catch |e| value`, `catch { .. }`, `catch |e| { .. }`; a block ends with a value or leaves;
  `catch return x`, `catch break`, `catch continue` are the short forms.
- `match f() { Ok(v) => .., Err(E::Bad(x)) => .., Err(e) => .. }`, `if let Ok(v) = f()`, `let Ok(v) = f() else { .. }`.
  `Ok` and `Err` are patterns only: a function still writes `return v` and `return E::Bad(1)`.
- `E!()` is success without a value; reaching the end of the function is success.
- `main` may return `E!()` or `E!i32`. An error prints `error: AppError::File(FileError::Denied)` to stderr, exit code 1.
- `{e}` prints an error with its data, without a derive.

## 5. References and views

- `&T` is allowed as a field type, a result type and a type argument (`Vec[&Point]`, `Option[&Item]`). Changing through a
  stored reference is not part of this wave: `inout` stays a parameter mode.
- Every value has a set of owners it looks into. Reading a field, building a struct, tuple or closure and calling a
  function pass the set on. What a result looks into comes from the body of the function; for `extern fn`, `dyn` calls and
  function values it is every reference and view argument.
- After the owner was freed, moved, could grow or left its scope, using a value that looks into it is an error. A value must
  not go to a place that lives longer than its owner (result, `static`, longer-lived container, thread).
- String literals and strings built by the program (`+`, f-strings) have no owner and go anywhere.
- A loop over a collection looks into it until the loop ends.
- No false alarms: `lib/`, `examples/`, `tests/` and the consumer repositories build as before
  (`tools/safety/safety_audit.sh`).

## 6. Threads

- `thread.spawn(|| ..) -> Thread[R]`, `t.join() -> R`. The closure takes its captures over (copy or move); collector
  objects and views of locals are rejected with the existing message `cannot be sent to another thread`.
- `thread.scope(|s| { s.spawn(|| ..) })` may borrow locals and joins every thread at the end.
- `std.sync`: `Mutex[T]` (`lock()` returns a guard with `value`, unlocks at the end of its scope; also `with g = m.lock()`),
  `RwLock[T]`, `Atomic[T]` for integers and `bool` (sequentially consistent unless an `Ordering` is given), `Channel[T]`,
  `Arc[T]`, `Once[T]`. `Atomic` and `Mutex` work as `static` with a constant start value.
- `--race=warn|error|off`: a `static mut` that a thread can reach while another thread writes it is reported as
  `shared between threads`. A static that is only written before the first thread starts is fine. This wave ships `warn`
  for the program's own files; `error` becomes the default once the consumer repositories are clean.
- `thread_start` and the other primitives stay; `docs/V1-BLOCKERS.md` #19 is answered by this section.

## 7. Generics

- Constant parameters: `struct Ring[T, const N: usize]`, `fn total[const N: usize](a: &[i32; N])`, argument = any constant
  expression, inferred from array arguments. An `impl` header repeats only the names: `impl Ring[T, N]`.
- Struct literals infer their arguments: `Pair { first: 1, second: "x" }`.
- `impl Show for Box[T]`, `impl Show for Vec[T] where T: Show`. Generic methods in interfaces: static calls only, a call
  through `dyn` is an error.

## 8. Keys, operators, small comfort

- `Map[K, V]` and `Set[K]` take every key type with `eq` and `hash`: numbers, `bool`, `char`, `str`, tuples and types with
  `#[derive(Eq, Hash)]`; a missing `hash` is an error that says `derive(Eq, Hash)`. `V` is any type, also move-only.
  One implementation: `BMap`, `BSet` and `Dict` become thin names over it or stay only as far as the frozen API needs them.
- `m[k]` reads (panics when the key is missing), `m[k] = v` sets, `m.get_opt(k) -> Option[V]`.
  Literal with a declared type: `let m: Map[str, i32] = {"a": 1}`.
- `a[i]` calls `index`, `a[i] = v` calls `set_index`; `% & | ^ << >>` call `rem bitand bitor bitxor shl shr`;
  `a += b` calls `add_assign` when it exists, else `a = a + b`.
- `priv` before a field or method: usable only in the declaring module. The default stays public.
- `fn` inside `fn` without captures. `_ = e` drops a result on purpose, also an error union.

## 9. Async

- `async fn main()` starts the loop; inside it the loop is ambient: `fut.sleep(ms)`, `fut.race(a, b)`, `fut.join(a, b)`,
  `fut.join_all(v)`, `fut.timeout(ms, f) -> Option[T]`, `Fut[T]` as a type name. A future that loses a race or a timeout is
  cancelled. `async fn` in `impl` blocks. The functions that take the loop as a parameter stay.

## 10. Build time

- A one-line change in `lib/firnc1` (50,000 lines, release-safe) builds in at most 1.5 s (today 6.3 s, cold 8.2 s), the
  result is byte-identical to a build without the cache. Design: `docs/CACHE.md`, "Function cache".

## 11. Panics and debugging

- A panic prints its call stack (function, file, line; inlined functions included) in every level except release-fast, on
  Linux x86-64, ARM64 and Windows. Allowed cost: 3 % binary size, no extra instructions outside the panic path.

## 12. Diagnostics for people and for AI

- Every diagnostic has a stable code (`error[F0123]: ..`). `firn explain F0123` shows cause, wrong and right example.
- `--diag=json`: one object per line with code, message, spans and suggested edits. `firn fix` applies the safe edits.
- `firn mcp`: a local MCP server (stdio) with `check`, `run`, `explain`, `doc`, so AI tools work without guessing.

## 13. Not in this wave

Macros and reflection (`compile_time.probe`), changing references in structs, inferred error sets (`!T`), the RISC-V back
end, a stable 1.0 release.
