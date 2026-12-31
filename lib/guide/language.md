# Firn for AI assistants

Dense reference for models and tools that write Firn (`.fi`). Every `firn` block below is compiled and run
with the release-safe compiler by `bash tools/llmdoc/check.sh`; every `firn-error` block must fail with the
quoted message. Read this before writing Firn: it is NOT Rust, C# or Python, even though it borrows from all three.

It ships with the compiler: `firn guide` lists the sections, `firn guide TOPIC` prints one, so it always fits the
installed version.

## 0. The 25 rules that prevent most mistakes

1. A statement ends at the end of the line; `;` is optional. Blocks use `{}`; `if`/`while`/`for` ALWAYS need `{}` and no parentheses around the condition.
2. `let` is fixed, `var` is mutable. Types are written after the name: `let x: i32 = 5`. Inference works for locals (`let x = 5` is `i32`).
3. Generics use square brackets: `Vec[i32]`, `Map[u32, i32]`, `fn f[T](x: T)`. Never `<>`.
4. Calls to generic type functions spell the arguments: `Vec[i32].new()`, `Pair[i32, str].new(1, "a")`.
5. There is no `null`, no `?:` ternary, no exceptions, no `for (;;)`, no `loop`, no `switch`, no `new`.
6. `if c { a } else { b }` and `match x { .. }` are expressions; both branches must have the same type; exactly one expression per branch (see section 7).
7. Struct fields: `struct P { x: i32, y: i32 }` — comma separated, no `var`, no `pub`, no semicolons. Literal: `P { x: 1, y: 2 }`.
8. Methods live in `impl P { fn len(*self) -> i32 { .. } }`; `*self` reads, `*mut self` writes. Inside, write `self.x`.
9. Errors are values: `error E { A, B(str) }`, `fn f() -> E!i32` (`E!()` without a success value), `try f()` passes the error up, `f() catch 0` replaces it, `f() catch |e| { .. }` handles it, `match f() { Ok(v) => .., Err(e) => .. }` splits it.
10. `?` only propagates `Option[T]`. It is not the error-union operator.
11. `Option[T]` is built with `opt_some[T](v)` / `opt_none[T]()` and read with `??` or `if let Some(x) = o { .. }`.
12. `println`, `print` and `eprintln` take ONE value (a `str`, number, `bool`, `char` or f-string). Combine values with an f-string: `println(f"x = {x}")`.
13. f-string holes cannot contain `"`, `{` or `}`: compute the value first, then interpolate a plain name.
14. Ranges are `0..n` (exclusive) and `0..=n` (inclusive); `for i in 0..n { .. }`; `for x in v { .. }` walks a `Vec`, a map, a set or an iterator (section 7.1).
15. `Vec`, `Map`, `Set` need no import. `Vec[T].new()` then `v.push(x)`; `v.len()` is `usize`; `v.get(i)` returns `0` when out of range.
16. `Map`/`Set` keys are any type with `eq` and `hash`: numbers, `bool`, `char`, `str`, tuples and `#[derive(Eq, Hash)]` types. A `str` key is stored as a view; for keys built at run time use `Dict[V]` (`std.dict`), which copies them.
17. `Vec` and `rt.Buf` are MOVE-ONLY: `let w = v`, passing `v` by value, and `",".join(v)` consume `v`. Pass `&v` to lend it.
18. A parameter written `x: &T` is a read-only loan, `x: inout T` is a mutable loan that the caller must write as `inout x`.
19. Integer arithmetic overflow panics in dev and release-safe builds; use `+%` `-%` `*%` for wrapping.
20. `int`, `long`, `double`, `float`, `string`, `byte` are C#-style aliases of `i32`, `i64`, `f64`, `f32`, `str`, `u8`. `char` is a type of its own (section 8.2).
21. `int.parse(s)` returns the number and ends the program with exit code 101 on garbage. `int.parse(s) catch 0` is the checked form.
22. Most std modules are available without `import`: `time.millis()`, `math.sqrt(x)`, `fs.read_text(p)`, `io.read_line()`.
23. Top level holds `fn`, `struct`, `enum`, `interface`, `impl`, `error`, `const`, `static`, `type`, `import`; `const` and `static` are not allowed inside functions.
24. `main` is `fn main() { .. }` or `fn main() -> i32 { .. return 0 }`; the return value is the exit code.
25. When unsure about a library function, read `lib/std/<module>.fi` or run `firn doc std.<module>`; do not guess names.

## 1. Basic syntax

```firn
fn main() {
    println("hello")
    let name = "firn"
    var count = 0
    count += 1
    count++
    println(f"{name} {count}")
}
```

```output
hello
firn 2
```

Line comments are `//`. Block comments are `/* .. */`. Identifiers are snake_case for values and functions, PascalCase for types.

`x++` and `x--` are statements, never expressions. `y = x++` does not exist.

```firn-error
// error: '++' is a statement
fn main() {
    var i = 0
    let y = i++
}
```

## 2. Types

| Type | Meaning |
|---|---|
| `i8 i16 i32 i64`, `u8 u16 u32 u64`, `isize usize` | integers; the literal default is `i32` |
| `f32 f64` | floats; `2.0` is `f64` |
| `bool` | `true` / `false`; operators `&& || !` |
| `str` | immutable text view (pointer + byte length), never null |
| `char` | one Unicode scalar (4 bytes), literal `'a'`; no arithmetic, `c as u32` is the code point |
| `[T; N]` | fixed array: `let a: [i32; 3] = [1, 2, 3]`, `let z: [i32; 4] = [0; 4]`; `N` may be a constant expression (`const` names, `module.NAME`, operators) |
| `(A, B)` | tuple: `let t = (1, "a")`, read `t.0`, `t.1`, unpack `let (a, b) = t`; also `(a, b) = (b, a)`, `fn f((a, b): (i32, i32))`, `match t { (0, y) => .., (x, _) => .. }`, `==` / `!=` |
| `Vec[T]`, `Map[K, V]`, `Set[K]` | collections (section 11) |
| `Option[T]` | maybe-value (section 9) |
| `E!T` | value or error of set `E` (section 9) |
| `fn(A) -> R` | function value (section 5) |
| `*T`, `*mut T`, `&T`, `inout T` | pointers and loans (section 14) |

Casts are `x as T` and are always explicit: `let big: i64 = small as i64`. There is no implicit widening between integer types of different size or sign. `as` binds tighter than prefix operators: write `(-x) as i64`, `(*p) as u64`.

```firn
fn main() {
    let small: u8 = 200
    let wide = small as i32 + 100
    let ratio = wide as f64 / 7.0
    let n: usize = 3
    let idx = n as i32 - 1
    println(f"{wide} {ratio:.3f} {idx}")
    let c: char = 'x'
    println(f"{c}")
}
```

```output
300 42.857 2
x
```

Character and byte literals: `b'0'` is an untyped integer literal (ASCII only); `'0'` takes the integer type its context asks for and is a `char` without one. Both fit `u8`, `u32` and `i32` operands directly; the escapes are `\n \r \t \0 \\ \' \"`. Write `b'0'` for byte data (`c - b'0'`, `c == b'/'`) and never the magic numbers `48` or `47`.

```firn
fn digit_value(c: u8) -> i32 {
    if c >= b'0' && c <= b'9' { return (c - b'0') as i32 }
    return -1
}

fn main() {
    var data = Vec[u8].new()
    data.push(b'4')
    data.push(b'x')
    let hi: u8 = b'\n'
    println(f"{digit_value(data[0])} {digit_value(data[1])} {hi}")
}
```

```output
4 -1 10
```

Mixing types without a cast is a compile error:

```firn-error
// error: expects two operands of the same integer type
fn main() {
    let a: i32 = 1
    let b: i64 = 2
    let c = a + b
}
```

## 3. Variables and constants

```firn
const LIMIT: i32 = 100
static mut HITS: i32 = 0
static NAME: str = "firn"                  // str statics are read-only (never `static mut`)
static mut SEEN: Vec[i32] = Vec[i32].new() // a Vec static starts empty; push in main

const fn group(x: i32) -> i32 {          // usable in `const` initializers
    match x {
        1 | 2 => { return 10 }
        _ => { return 30 }
    }
}
const LOW: i32 = group(2)

fn bump() {
    HITS += 1
}

fn main() {
    let fixed = 5
    var moving = fixed
    moving += LIMIT
    bump()
    bump()
    let shadow = moving
    println(f"{fixed} {moving} {shadow} {HITS}")
}
```

```output
5 105 105 2
```

`let x = 1; x = 2` is rejected:

```firn-error
// error: bound with 'let' and cannot be modified
fn main() {
    let x = 1
    x = 2
}
```

A `const fn` also computes floats and whole structs. A struct `const` is an immutable `static`:

```firn
struct Point { x: i32, y: i32 }
const fn corner(n: i32) -> Point { return Point { x: n, y: n * 2 } }
const fn half(a: f64) -> f64 { return a / 2.0 }
const P: Point = corner(3)
const H: f64 = half(5.0)

fn main() {
    println(f"{P.x + P.y} {H}")
}
```

```output
9 2.5
```

`comptime for f in fields_of[T]()` copies its body once per field of `T`. Inside, only `f.name` (the field name as text) and `value.(f)` (the field) exist. `T` is a struct declared in the same file, not a type parameter.

```firn
struct Point { x: i32, y: i32 }

fn main() {
    let p = Point { x: 1, y: 2 }
    comptime for f in fields_of[Point]() { println(f"{f.name}={p.(f)}") }
}
```

```output
x=1
y=2
```

`macro name(p: expr, b: block) { .. }` works on tokens: each call is replaced by the body. A macro is local to its file, names the body binds (`let`, `var`, `for`) never capture the caller's, and a parameter cannot be used inside an f-string of the body. Prefer a function wherever a function can do it.

```firn
macro unless(cond: expr, body: block) { if !(cond) body }

fn main() {
    unless(false, { println("3") })
}
```

```output
3
```

`const` and `static` exist only at the top level:

```firn-error
// error: only allowed at top level
fn main() {
    const MAX: i32 = 10
}
```

## 4. Functions

```firn
fn add(a: i32, b: i32) -> i32 {
    return a + b
}

fn greet(name: str, times: i32 = 2, shout: bool = false) -> str {
    var out = ""
    for i in 0..times {
        out = out + name
    }
    if shout { return out.to_upper() }
    return out
}

fn sum(xs: ..int) -> int {
    var total = 0
    for x in xs { total += x }
    return total
}

fn divmod(a: i32, b: i32) -> (i32, i32) {
    return (a / b, a % b)
}

fn main() {
    println(f"{add(2, 3)}")
    println(greet("ab"))
    println(greet("ab", shout: true))
    println(f"{sum(1, 2, 3)} {sum()}")
    let (q, r) = divmod(17, 5)
    println(f"{q} {r}")
}
```

```output
5
abab
ABAB
6 0
3 2
```

- The last expression is NOT an implicit return: write `return`. (Only `if`/`match` used as an expression produce a value, section 7.)
- Parameters are immutable inside the function. Default values must be constants; named arguments follow positional ones. Works for functions, methods, `Type.function(..)` and generic functions/methods (not for function values, closures or `impl I for T`).
- Overloading does not exist: one name, one function per scope.
- A `fn` inside a function body is allowed and captures nothing (use a closure for that, section 5). It is visible from its declaration to the end of the block, may call itself, and takes no type parameters.
- `_ = f()` drops a result on purpose, also an error union.
- A function that returns nothing has no `->`. `main` takes no parameters and returns nothing, `i32`, `E!()` or `E!i32` (section 9.1).

```firn-error
// error: expected
fn main() {
    let c = true
    if c println("x")
}
```

### 4.1 Calling conventions of arguments

Pass scalars and `str` by value. Pass a struct or `Vec` you only read as `&v`, a struct you modify as `inout v` (the call site repeats the word).

```firn
struct Acc { total: i32 }

fn show(a: &Acc) -> i32 { return a.total }
fn add(a: inout Acc, n: i32) { a.total += n }

fn main() {
    var acc = Acc { total: 1 }
    add(inout acc, 5)
    println(f"{show(&acc)}")
}
```

```output
6
```

```firn-error
// error: is 'inout' and must be passed as 'inout x'
struct Acc { total: i32 }
fn add(a: inout Acc, n: i32) { a.total += n }
fn main() {
    var acc = Acc { total: 1 }
    add(&acc, 5)
}
```

## 5. Function values and closures

`fn(A) -> R` is a value type (one machine word). A lambda `|a, b| expr` or `|a: i32| -> i32 { .. }` is a value of that type, with or without captured variables: no `gc`, no `try`.

```firn
fn apply(f: fn(i32) -> i32, x: i32) -> i32 { return f(x) }
fn double(x: i32) -> i32 { return x * 2 }
fn make_adder(n: i32) -> fn(i32) -> i32 { return |x: i32| x + n }

struct Op { run: fn(i32, i32) -> i32 }

fn main() {
    let k = 3
    let scale = |x: i32| x * k
    let inc: fn(i32) -> i32 = |x| x + k
    let op = Op { run: |a, b| a * b + k }
    let add5 = make_adder(5)
    println(f"{apply(double, 4)} {apply(|x| x * x, 5)} {apply(scale, 4)}")
    let block = apply(|x: i32| -> i32 { return x * k }, 4)
    println(f"{inc(1)} {op.run(3, 4)} {add5(9)} {block}")
}
```

```output
8 25 12
4 15 14 12
```

- Parameter types come from the context: argument of a function or method, typed `let`, `return`, struct field. When every parameter is typed (`|x: i32| x * k`) no context is needed and the result type is taken from the body.
- A lambda with an untyped parameter and no context is rejected: `let f = |x| x + 1` fails with "cannot infer the types of this lambda here". Type the parameter or the `let`.
- A closure captures any local name: numbers, `str`, structs, arrays, `Gc[T]`, `Vec`. What it only reads is a COPY taken when the closure is created.
- A closure that stays in the function (passed to a parameter that is only called, like `v.each(|x| ..)`, or `let f = |..| ..` that is only called or passed on like that) may change captured variables, and the change is visible outside. It allocates nothing and works without the GC heap (`profile kernel`, `--no-gc`, `#[no_gc]`).
- A closure that leaves the function (returned, stored in a field / array / `Vec`, given to an unknown function) keeps copies: assigning to a captured name is an error there ("'n' is captured by value and cannot be assigned inside the closure"). It takes a captured `Vec` over (the outer name is moved) and cannot capture a value with a `drop`. Its record is a GC object, so it needs the GC heap; out of memory panics.
- Do not change a variable in the closure while the same call works on it: `v.each(|x| v.push(x))` is an error, collect into a second `Vec`.
- Closures cannot call themselves; recurse through a named `fn`.

```firn-error
// error: cannot infer the types of this lambda here
fn main() {
    let f = |x| x + 1
}
```

```firn-error
// error: is captured by value and cannot be assigned inside the closure
fn counter() -> fn(i32) {
    var n = 1
    return |x: i32| { n = n + x }
}
fn main() { counter()(2) }
```

### 5.1 Closure methods on `Vec[T]`

`map`, `filter`, `fold`, `each`, `for_each`, `any`, `all`, `count`, `find`, `sum` and `sort_by` need no import. The callback gets the element BY VALUE (`sort_by` gets two element pointers), so `T` must be copyable (number, `bool`, `str`, plain struct).

```firn
fn main() {
    var v = Vec[i32].new()
    v.push(1)
    v.push(2)
    v.push(3)
    v.push(4)
    let k = 3
    let w = v.map(|x| x * k)
    let big = v.filter(|x| x > k)
    let hit = v.find(|x| x > 2)
    let half = v.map(|x| x as f64 / 2.0)
    println(f"{half[0]} {v.fold(0, |a, x| a + x)}")
    println(f"{w.len()} {w.sum()} {big.len()} {hit.val}")
    println(f"{v.any(|x| x == 4)} {v.all(|x| x > 1)} {v.count(|x| x % 2 == 0)}")
    v.sort_by(|a, b| *a > *b)
    v.each(|x| println(f"item {x}"))
}
```

```output
0.5 10
4 30 1 3
true false 2
item 4
item 3
item 2
item 1
```

- `map` may change the element type: the result of the lambda decides (`v.map(|x| x as f64)` is a `Vec[f64]`). `fold(init, |acc, x| ..)` returns the accumulator.
- Own generic methods: `fn map2[U](*self, f: fn(T) -> U) -> U` in any `impl` block and in interfaces (also with a default body; `Self` is the implementing type). Not callable through `dyn I`. The type arguments are inferred, never written at the call.
- `find` returns an `Option[T]` struct: check `.has` before reading `.val`.
- `v.Select(f)`, `v.Where(f)`, `v.FirstOrDefault(f)` (= `find`), `v.OrderBy(less)` (= `sort_by`), `v.Aggregate(init, f)` (= `fold`), `v.Any(f)`, `v.All(f)`, `v.ForEach(f)`, `v.Sum()` are the C# spellings of the same methods. `Count` and `First` keep their old meaning (`len`, `first`): write `v.count(f)`.

## 6. Structs, enums, interfaces, generics

### 6.1 Structs and methods

```firn
struct Point { x: i32, y: i32 }

impl Point {
    fn new(x: i32, y: i32) -> Point { return Point { x: x, y: y } }
    fn dist2(*self) -> i32 { return self.x * self.x + self.y * self.y }
    fn shift(*mut self, dx: i32) { self.x += dx }
}

#[derive(Default)]
struct Config { width: i32, name: str }

fn main() {
    var p = Point.new(3, 4)
    p.shift(1)
    println(f"{p.dist2()} {p.x}")
    let c = Config.default()
    println(f"[{c.width}] [{c.name}]")
}
```

```output
32 4
[0] []
```

### 6.1a Operators, `[]` and private members

| written | method called on the left operand |
|---|---|
| `a + b`, `-`, `*`, `/` | `add`, `sub`, `mul`, `div` |
| `%`, `&`, `\|`, `^`, `<<`, `>>` | `rem`, `bitand`, `bitor`, `bitxor`, `shl`, `shr` |
| `a += b` (every operator) | `add_assign(*self, b)` if it exists, else `a = a + b` |
| `a[i]` / `a[i] = v` | `index(i)` / `set_index(i, v)` |

`priv` in front of a field or method makes it usable only inside the declaring module (the default is public).

```firn
struct Ring { priv slots: [i32; 4] }

impl Ring {
    fn index(*self, i: usize) -> i32 { return self.slots[i % 4] }
    fn set_index(*mut self, i: usize, v: i32) { self.slots[i % 4] = v }
}

fn main() {
    var r = Ring { slots: [0, 0, 0, 0] }
    r[1] = 9
    r[5] += 1
    println(f"{r[1]}")
}
```

```output
10
```

- Field syntax is `name: Type,`. Not `var x: i32;`, not `pub`.
- A function in `impl` without `self` is an associated function: `Point.new(..)` (a dot, not `::`).
- `*self` / `*mut self` are the receivers. A `*mut self` method needs a `var` (or a pointer / `inout` parameter): on a `let` it is an error (`'P.shift' changes its receiver, but 'p' is bound with 'let' and cannot be modified`). `self.x` auto-derefs. `fn f(self)` without `*` is only used inside std impls on builtins.
- Struct literals always name every field. `..base` update syntax does not exist.
- `#[derive(Default)]`, `Debug`, `Eq`, `Clone` exist; the struct needs no `impl` for them.

```firn-error
// error: expected a name for a struct field
struct P { var x: i32; y: i32 }
fn main() {}
```

A field may be written without a value (`Point { x, y }` means `x: x, y: y`), and `..base` fills
the remaining fields from another value of the same struct. A struct that holds a `Vec` is moved
by `..base`; a plain one is copied.

```firn
struct Point { x: i32, y: i32 }

fn main() {
    let x = 3
    let a = Point { x, y: 4 }
    let b = Point { y: 10, ..a }
    println(f"{a.x} {a.y} {b.x} {b.y}")
}
```

```output
3 4 3 10
```

### 6.2 Enums and match

```firn
struct Point { x: i32, y: i32 }
enum Shape { Circle(i32), Rect(Point, Point), Empty }

fn describe(s: &Shape) -> str {
    return match *s {
        Shape::Circle(r) => f"circle {r}",
        Shape::Rect(a, b) => f"rect {a.x},{b.y}",
        Shape::Empty => "empty",
    }
}

fn kind(n: i32) -> str {
    match n {
        0 => { return "zero" }
        1 | 2 => { return "small" }
        _ => { return "big" }
    }
}

fn main() {
    let s = Shape::Circle(4)
    println(describe(&s))
    let e = Shape::Empty
    println(describe(&e))
    println(kind(2))
}
```

```output
circle 4
empty
small
```

Variants are referenced with `::` (`Shape::Empty`). `match` must be exhaustive; `_` is the wildcard. Match arms are `pattern => expr` separated by commas or newlines.

Integer patterns also take ranges `lo..=hi` and alternatives `a | b`; bounds may be byte or character literals:

```firn
fn class(c: u8) -> i32 {
    match c {
        b'0'..=b'9' => { return 1 }
        b'a'..=b'f' | b'A'..=b'F' => { return 2 }
        b' ' => { return 3 }
        _ => { return 0 }
    }
}

fn main() {
    println(f"{class(b'7')} {class(b'C')} {class(b' ')} {class(b'z')}")
}
```

```output
1 2 3 0
```

The same patterns work in `match`, `if let`, `while let`, `let .. else` and, when they cannot fail, in `let` and `for` heads: text, names, `name @ pattern`, structs (`Point { x: 0, y }`, `Point { x, .. }`), nested payloads and tuples, and sequences over arrays and `Vec` (`[]`, `[a]`, `[first, ..]`, `[first, ..rest]`, `[.., last]`). `pattern if condition =>` is a guard; a guarded arm never counts for exhaustiveness. `match r` on a reference needs no `*`. The `else` block of `let .. else` must leave (`return`, `break`, `continue`).

```firn
import std.option

struct Point { x: i32, y: i32 }

fn place(p: Point) -> str {
    return match p {
        Point { x: 0, y } => f"axis {y}",
        Point { x, .. } if x < 0 => "left",
        Point { x, y } => f"{x},{y}",
    }
}

fn shape(v: &Vec[i32]) -> str {
    match v {
        [] => { return "empty" }
        [only] => { return f"one {only}" }
        [first, ..rest] => { return f"{first} and {rest.len()} more" }
    }
}

fn half(n: i32) -> Option[i32] {
    if n % 2 == 0 { return Some(n / 2) }
    return None
}

fn show(n: i32) -> str {
    let Some(x) = half(n) else { return "odd" }
    return f"half {x}"
}

fn main() {
    println(place(Point { x: 0, y: 4 }))
    var v = Vec[i32].new()
    println(shape(&v))
    v.push(4)
    v.push(5)
    println(shape(&v))
    println(f"{show(10)} {show(7)}")
    var cells = 0
    outer: for i in 0..5 {
        for j in 0..5 {
            if j == 2 { continue outer }
            if i == 3 { break outer }
            cells += 1
        }
    }
    println(f"{cells}")
}
```

```output
axis 4
empty
4 and 1 more
half 5 odd
6
```

### 6.3 Interfaces and generics

Generics are monomorphized. Bounds are written with `where`. Constant parameters: `struct Ring[T, const N: usize] { data: [T; N] }`, `fn total[const N: usize](a: &[i32; N])` (only `usize`); the argument is a constant expression (`Ring[i32, SIZE * 2]`), inferred from array arguments (`total(&[1, 2, 3])`); an `impl` header repeats only the names (`impl Ring[T, N]`). A literal may be borrowed for one call: `f(&[1, 2])`, `f(&Point { x: 1 })`. Struct literals infer their arguments (`Pair { first: 1, second: "x" }`) from the expected type, else from the field values. Generic functions usually infer from their arguments; calls on a generic TYPE must spell them (`Pair[i32, str].new(..)`).

Type aliases: `type Idx = u32`, `type V[T] = Vec[T]`. An alias is another name for a type and only usable as a type (`var v: V[i32] = Vec[i32].new()`); a generic alias is visible in its own file only.

```firn
import std.vec

interface Shape { fn area(*self) -> f64 }
struct Sq { s: f64 }
impl Shape for Sq { fn area(*self) -> f64 { return self.s * self.s } }

struct Pair[A, B] { first: A, second: B }
impl Pair[A, B] {
    fn new(a: A, b: B) -> Pair[A, B] { return Pair[A, B] { first: a, second: b } }
    fn swap(*self) -> Pair[B, A] { return Pair[B, A] { first: self.second, second: self.first } }
}

fn area_of[S](s: &S) -> f64 where S: Shape { return s.area() }
fn largest[T](a: T, b: T) -> T where T: Ord {
    if a.less(&b) { return b }
    return a
}
fn identity[T](x: T) -> T { return x }

fn main() {
    let sq = Sq { s: 3.0 }
    println(f"{area_of(&sq)}")
    let p = Pair[i32, str].new(1, "x")
    let q = p.swap()
    println(f"{q.first} {q.second}")
    println(f"{largest(3, 9)} {identity[i32](5)} {identity(7)}")
}
```

```output
9
x 1
9 5 7
```

```firn-error
// error: needs type arguments
struct Pair[A, B] { first: A, second: A, third: B }
fn main() {
    let p = Pair { first: 1, second: 2 }
}
```

## 7. Control flow

```firn
fn grade(score: i32) -> str {
    if score >= 90 { return "A" }
    else if score >= 80 { return "B" }
    return "C"
}

fn main() {
    var total = 0
    for i in 0..5 { total += i }
    for i in 0..=5 { total += i }
    var n = 0
    while n < 3 { n += 1 }
    while true {
        n += 1
        if n > 5 { break }
        if n == 4 { continue }
    }
    println(f"{total} {n} {grade(85)}")
    let size = if total > 10 { "big" } else { "small" }
    let word = match n {
        6 => "six",
        _ => "other",
    }
    println(f"{size} {word}")
}
```

```output
25 6 B
big six
```

- Conditions never take parentheses and the body always takes braces.
- No `loop`, no `do..while`, no C-style `for`. Use `while true { .. }` with `break`.
- `if` as an expression needs `else`. A branch may hold statements followed by a final value expression (the last expression without `return` is the branch value); `match` as an expression works the same way.
- `for x in v` walks a `Vec` (by value for scalars); `for c in s` walks the characters (`char`) of a `str`, `for b in s.bytes()` the bytes. Use `for i in 0..v.len()` for indexes.
- `for x in e` takes a range, an array, a `Vec` or view, a `str`, a call (`for row in text.split("\n")`), a map or set, or an iterator (section 7.1). A `Vec` returned by the call is not freed; bind it with `let` if you need to free it.
- A struct literal cannot stand in a `for` head: `let c = Count { n: 3 }` first, then `for x in c`.
- Labels: `outer: for ..` / `outer: while ..`, then `break outer` / `continue outer` (same line).
- `x in v` tests membership in a fixed array, `Vec`, `Set`, `Map` (keys), `str` (substring) or any type with `contains`/`has`; negate as `!(x in v)` (there is no `not in`). `a.len()` also works on a fixed array.

```firn
fn compute(n: i32) -> i32 {
    let r = if n > 0 {
        let doubled = n * 2
        doubled + 1
    } else {
        0
    }
    var wrap: i32 = 2147483647
    wrap = wrap +% 1
    return r + (wrap < 0) as i32
}

fn main() {
    let label = match compute(3) {
        8 => "eight",
        _ => "other",
    }
    println(f"{compute(3)} {compute(0)} {label}")
}
```

```output
8 1 eight
```

```firn-error
// error: '?' is not a conditional operator
fn main() {
    let c = true
    let a = c ? 1 : 2
}
```

```firn-error
// error: expected ':' after the field name in the struct literal
fn main() {
    var i = 0
    loop {
        i += 1
    }
}
```

### 7.1 Iteration: what `for` walks, and lazy chains

`for x in e` walks a range, an array, a `Vec` or view, a `str`, a map or set, a value with
`next(*mut self) -> Option[T]` (an iterator) or a value with `iter(*self)` that returns one.
`for k in m` walks the keys, `for (k, v) in m` the pairs; every tuple is unpacked in the loop head.

A chain starts with `v.iter()`, a range in parentheses or a value of a type with `impl Iterator`.
Adapters are lazy (`map filter take skip take_while skip_while enumerate zip chain step_by rev
flat_map`), ends run it (`collect fold sum count min max any all find first last join each`).
`v.map(f)` and `v.filter(f)` directly on a `Vec` stay eager and return a `Vec`. `rev` works on
ranges, `Vec`s and `map`/`filter`/`chain` over them, not on `step_by` (write `rev().step_by(n)`).

```firn
struct Evens { n: i32 }
impl Iterator for Evens {
    type Item = i32
    fn next(*mut self) -> Option[i32] {
        self.n += 2
        return Some(self.n)
    }
}

fn main() {
    var v = Vec[i32].new()
    for i in 0..10 { v.push(i) }
    let odd_squares = v.iter().filter(|x| x % 2 == 1).map(|x| x * x).take(3).collect()
    for (i, x) in odd_squares.iter().enumerate() { println(f"{i}:{x}") }
    for c in v.chunks(4) { println(f"chunk of {c.len()}") }
    println(f"{(0..10).rev().step_by(3).count()} {v.iter().sum()}")
    println(Evens { n: 0 }.take(3).map(|x| x.to_str()).join(" "))
    var m = Map[u32, u32].new()
    m.set(1, 10)
    for (k, val) in m { println(f"{k}={val}") }
}
```

```output
0:1
1:9
2:25
chunk of 4
chunk of 4
chunk of 2
4 45
2 4 6
1=10
```

## 8. Strings and f-strings

`str` is an immutable view: a pointer and a byte length. A string literal is a `str`. `s + t` concatenates and returns a new `str`; `==` compares content. There is no `char` indexing: `s.length()` counts BYTES, `s.char_count()` counts characters.

```firn
fn main() {
    let s = "  Hello, World  "
    let t = s.trim()
    println(f"[{t}] {t.length()} {t.to_upper()} {t.contains("World")}")
    println(f"{t.starts_with("He")} {t.ends_with("d")} {t.index_of("o")} {t.replace("l", "L")}")
    println(t.substring(0, 5) + "!" + "ab".repeat(2))
    let words = "a b  c".split_whitespace()
    let parts = "x,y,z".split(",")
    println(f"{words.len()} {parts.len()} {","}")
    println("-".join(parts))
    println("7".pad_left(3, 48))
    println(f"{"é".length()} {"é".char_count()} {t == "Hello, World"}")
}
```

```output
[Hello, World] 12 HELLO, WORLD true
true true 4 HeLLo, WorLd
Hello!abab
3 3 ,
x-y-z
007
2 1 true
```

Building strings: `+` with `str` operands, or an f-string. Numbers need `.to_str()` for `+`; f-strings convert by themselves.

Text over several lines: `"""..."""` (escapes work, a line break right after the opening quotes is dropped, no re-indenting). Raw text without escapes: `r"c:\new"` or `r#"say "hi""#`.

### 8.1 f-string rules

- `f"text {expr} more"`; `{{` and `}}` are literal braces. Format spec after a colon follows Python: `{x:.2f}`, `{n:>6}`, `{n:06}`, `{n:x}`.
- A hole takes any expression: text and character literals, `if` / `match`, struct literals, closures and nested f-strings. `{x:.2}` is `.2f` for a float, `{v:?}` prints a `#[derive(Debug)]` value.
- An f-string is accepted wherever a `str` is expected (argument, `let s: str = f".."`, `return`, field, `+`).
- `println`, `print` and `eprintln` take whatever a hole takes: `println(5)`, `println(c)`. A struct is an error: print `f"{v:?}"`.

```firn
fn main() {
    let n = 7
    let name = "firn"
    let key = "k"
    let label: str = f"{name}:{n:03}"
    let pi = 3.14159
    println(label)
    println(f"{pi:.2f} {n * 2} {{literal}} {key}")
    println("n=" + n.to_str())
}
```

```output
firn:007
3.14 14 {literal} k
n=7
```

```firn
#[derive(Debug)]
struct P { x: i32, y: i32 }

fn main() {
    let x = 2
    let p = P { x: 1, y: 2 }
    println(f"{if x > 0 { "up" } else { "down" }} {f"{x}!"}")
    println(x * 21)
    println(f"{2.5:.2} {p:?}")
}
```

```output
up 2!
42
2.50 P { x: 1, y: 2 }
```

```firn-error
// error: cannot print a value of type P
struct P { x: i32 }

fn main() {
    println(P { x: 1 })
}
```

### 8.2 Characters

`char` is its own type. A literal `'a'` takes the integer type its context asks for (`let b: u8 = 'a'`), otherwise it is a `char`. `c as u32` is the code point, `u8 as char` is allowed, any other number needs `char.from_u32(n)` (`Option[char]`). No arithmetic on `char`: write `c as u32 - '0' as u32` or `c.to_digit(10)`.

`for c in s` yields `char`, `s.bytes()` yields `u8`, `s.char_at(i)` is an `Option[char]` that counts characters. Methods: `is_digit is_alpha is_alnum is_space is_upper is_lower to_upper to_lower to_digit(radix) len_utf8`; `chars.collect(s)` is a `Vec[char]`.

```firn
fn main() {
    let s = "h\u{e9}7"
    var bytes = 0
    for b in s.bytes() { bytes += 1 }
    for c in s {
        print(f"{c.to_upper()} {c as u32} {c.is_digit()}; ")
    }
    println("")
    println(f"{bytes} {s.char_count()} {s.char_at(1).unwrap_or('?')}")
}
```

```output
H 104 false; É 233 false; 7 55 true; 
4 3 é
```

## 9. Error handling

Firn has no exceptions. Expected failures are values.

### 9.1 Error unions `E!T`

A variant of an error set may carry data, like an enum variant. `E!()` is "success without a value".

```firn
error FileError { Denied, NotFound(str) }
error AppError { Config, File(FileError) }

fn open(n: i32) -> FileError!i32 {
    if n == 0 { return FileError::NotFound("a.txt") }
    if n < 0 { return FileError::Denied }
    return n * 2
}

fn load(n: i32) -> AppError!i32 {
    let a = try open(n)          // wraps the cause as AppError::File(..)
    return a + 1
}

fn check(n: i32) -> FileError!() {
    if n < 0 { return FileError::Denied }
}

fn main() {
    println(f"{load(5) catch 0} {load(0) catch 99}")
    let b = load(-1) catch |e| {
        println(f"failed: {e}")
        7
    }
    println(f"{b}")
    let text = match open(0) {
        Ok(v) => f"ok {v}",
        Err(FileError::NotFound(path)) => f"missing {path}",
        Err(e) => f"other {e}",
    }
    println(text)
    if let Ok(v) = open(4) { println(f"{v}") }
    check(1) catch |e| { println(f"{e}") }
    for i in 0..3 {
        let v = open(i) catch continue
        println(f"{v}")
    }
}
```

```output
11 99
failed: AppError::File(FileError::Denied)
7
missing a.txt
8
2
4
```

- `return value` and `return E::Variant` both work in a function returning `E!T`. `Ok` and `Err` are patterns only, never values.
- `try expr` needs a function returning an error union of the same set, or of a set with exactly ONE variant whose only payload is the other set (the cause is wrapped into it).
- `expr catch value`, `expr catch |e| value` and `expr catch { .. }` / `catch |e| { .. }` replace the error; a block ends with a value or leaves. `catch return x`, `catch break`, `catch continue` leave directly.
- `match` on an error union takes `Ok(v)` and `Err(..)` (`Err(E::V(x))`, `Err(e)`, `Err(_)`) and checks that all are covered; `if let` and `let .. else` work too. There is no `.is_ok()` / `.unwrap()`.
- `{e}` prints an error with its data. A set with data compares with `==` only against a variant without data.
- `main` may return `E!()` or `E!i32`: an error is printed as `error: ..` to stderr and the exit code is 1.
- The result of an error-union call must not be discarded.

```firn-error
// error: 'try' yields errors of the set
error A { X }
error B { Y }
fn f() -> A!i32 { return A::X }
fn g() -> B!i32 { return try f() }
fn main() { let _ = g() catch 0 }
```

```firn-error
// error: the result must not be discarded
error E { A }
fn f() -> E!i32 { return 1 }
fn main() {
    f()
}
```

### 9.2 Parse errors

`int.parse(s)` returns the number and exits with code 101 on bad text (like an unhandled exception). `int.parse_checked(s)` returns `ParseError!i32` (`Empty`, `Invalid`, `Overflow`). `catch`/`try` directly behind `T.parse(..)` use the checked form automatically. `T.try_parse(s, &out)` returns `bool`.

```firn
fn read_port(s: str) -> ParseError!i32 {
    let n = try int.parse_checked(s)
    return n + 1
}

fn main() {
    let a = int.parse("42")
    let b = int.parse("4x") catch -1
    let c = f64.parse("2.5") catch 0.0
    var d: i64 = 0
    let ok = i64.try_parse("77", &d)
    println(f"{a} {b} {c} {ok} {d}")
    println(f"{read_port("8080") catch 0} {read_port("x") catch 0}")
}
```

```output
42 -1 2.5 true 77
8081 0
```

Type spellings before `.parse`: `int long uint ulong float double i32 i64 u32 u64 f32 f64 bool`.

### 9.3 Option and `?` and `??`

`Option[T]` has fields `has: bool` and `val: T`. Build with `opt_some[T](v)` and `opt_none[T]()`; the short forms `Some(v)` / `opt_some(v)` and `None` / `opt_none()` infer `T` from the arguments or the expected type (`let o: Option[i32] = None`, `return None`, a typed parameter), `let o = None` is an error. Methods: `o.is_some()`, `o.is_none()`, `o.unwrap()` (exit 101 when empty), `o.unwrap_or(d)`, `o.or(b)`; with a move-only payload (`Option[Vec[i32]]`) these three move the payload out and `o` is gone. `?` propagates an empty Option out of a function that returns `Option[U]`. `a ?? b` supplies a default.

```firn
struct User { age: i32, nick: Option[str] }

fn find(id: i32) -> Option[User] {
    if id == 1 { return opt_some[User](User { age: 30, nick: opt_none[str]() }) }
    return opt_none[User]()
}

fn main() {
    let age = find(1)?.age ?? 0
    let other = find(2)?.age ?? -1
    var nick = find(1)?.nick
    nick ??= "anon"
    println(f"{age} {other} {nick ?? "?"}")
}
```

```output
30 -1 anon
```

```firn
fn half(n: i32) -> Option[i32] {
    if n % 2 == 0 { return opt_some[i32](n / 2) }
    return opt_none[i32]()
}

fn quarter(n: i32) -> Option[i32] {
    let h = half(n)?
    return half(h)
}

fn main() {
    let a = half(10) ?? 0
    let b = half(7) ?? 99
    let c = quarter(8) ?? 0
    let d = quarter(6) ?? 55
    println(f"{a} {b} {c} {d}")
    let o = half(4)
    if o.has { println(f"has {o.val}") }
    if let Some(x) = half(12) {
        println(f"some {x}")
    } else {
        println("none")
    }
    let chained = half(3) ?? half(8) ?? 0
    println(f"{chained}")
}
```

```output
5 99 2 55
has 2
some 6
4
```

`??` also takes an `Option[T]` on the right and works in any expression position. `a?.x` and `a?.method()` read through an Option (the result is an Option), and `a ??= b` fills an empty one. `?` is NOT the error-union operator; using it in a function that does not return `Option` fails:

```firn-error
// error: '?' needs a function that returns 'Option[T]'
fn g() -> ParseError!i32 { return int.parse_checked("5") }
fn main() -> i32 {
    let z = g()?
    return 0
}
```

`null` does not exist:

```firn-error
// error: Firn has no null
fn main() {
    let s = null
}
```

## 10. Prelude: what works without `import`

`println`, `print`, `readln()`, `format(tpl, a, b, ..)`, `Vec`, `Map`, `Set`, `Option`, `T.parse(..)`, `x.to_str()`, the string and number methods (`.trim()`, `.abs()`, `.sqrt()`, ..), `chars.`, `parse.`, `format.` and every `std` module used as `name.member` (`io.`, `time.`, `math.`, `fs.`, `json.`, `process.`, `env.`, ...). The compiler adds the import when the name is only used as `module.member` in the file. A local variable, parameter, field or function with the same name as the module switches that module's auto-import off.

Explicit imports are still valid and needed for modules outside `std` and for generic helper functions: `import std.vec`, `import std.vecfn`, `import net.web`, `import jobs.jobs`. Module path = path below `lib/`; use the last segment as the qualifier (`import net.web` then `web.get(..)`). `--no-prelude` turns the pass off. Arguments of `format(..)` must be variables with an explicit type (`let n: int = int.parse(s)`); an inferred `let`, an integer literal or a computed expression there fails with "generic function '__fmt_show' needs type arguments". f-strings have no such limit. `.len()` returns `usize`; do not add it to an `i32` without `as`.

```firn
fn main() {
    let t0 = time.millis()
    let n: int = int.parse("12")
    let m: int = 8
    let sum: int = n + m
    let s = format("{0} + {1} = {2}", n, m, sum)
    println(s)
    println(f"{math.abs(0 - 3)} {t0 >= 0}")
}
```

```output
12 + 8 = 20
3 true
```

## 11. Collections

`Vec[T]`, `Map[K, V]`, `Set[K]` are generic library types; their methods take the receiver implicitly. Out of range or missing: `get`, `first`, `last`, `pop` return `0` (the zero value), `index_of` returns `len()`. Check `is_empty()` / `contains(x)` / `has(k)` first. Indexes are `usize`; a plain `i32` loop variable from `0..n` converts automatically in ranges and `v[i]`, but `v.get(x)` with an `i32` variable needs `x as usize`.

| Vec[T] | |
|---|---|
| `Vec[T].new()`, `len()`, `is_empty()`, `push(x)`, `set(i, x)`, `insert(i, x)`, `clear()`, `reverse()`, `extend(other)` | any `T` |
| `pop()`, `get(i)`, `first()`, `last()`, `remove_at(i)`, `contains(x)`, `index_of(x)` | `T` = numbers, `str`, bool, pointers |
| `sort()`, `min()`, `max()` | `T` with `Ord`: numbers and `str` (byte order) |
| `v[i]`, `v[i].field` | every `T` |

| Map[K, V] / Set[K] (K: any type with `eq` and `hash`) | |
|---|---|
| `Map[K, V].new()`, `set(k, v)`, `get(k)`, `get_or(k, d)`, `has(k)`, `remove(k)`, `keys()`, `values()`, `len()`, `clear()` | `keys()`/`values()` return a NEW `Vec` |
| `Set[K].new()`, `add(k)` (true if new), `has(k)`, `remove(k)`, `len()`, `clear()` | |
| `m[k]`, `m[k] = v`, `m[k] += v`, `m.get_opt(k) -> Option[V]`, `let m: Map[str, i32] = {"a": 1}`, `let s: Set[str] = {"a"}` | `m[k]` panics when the key is missing |

Helpers taking pointers (`import std.vec`/`std.vecfn`): `vec_sort_by[T](&v, less)`, `vec_filter[T](&v, pred, &out)`, `vec_map[T, U](&v, f, &out)`, `vec_sum[T](&v)`, `vec_any`, `vec_all`, `vec_min_by`. Callbacks receive POINTERS to elements (`fn(*T) -> bool`); a lambda parameter dereferences automatically.

```firn
import std.vecfn

struct Person { name: str, age: i32 }

fn is_even(x: *i32) -> bool { unsafe { return *x % 2 == 0 } }

fn main() {
    var v = Vec[i32].new()
    for i in 0..6 { v.push(6 - i) }
    v.sort()
    var evens = Vec[i32].new()
    vec_filter[i32](&v, is_even, &evens)
    println(f"{v.get(0)} {v.last()} {v.len()} {v.contains(3)} {evens.len()} {vec_sum[i32](&v)}")

    var people = Vec[Person].new()
    people.push(Person { name: "bo", age: 41 })
    people.push(Person { name: "al", age: 30 })
    vec_sort_by[Person](&people, |a, b| a.age < b.age)
    println(f"{people[0].name} {people[1].age}")

    var ages = Map[u32, i32].new()
    ages.set(1, 30)
    ages.set(2, 41)
    let keys: Vec[u32] = ages.keys()
    var total = 0
    for k in keys { total += ages.get(k) }
    var seen = Set[u32].new()
    println(f"{total} {ages.get_or(9, 0 - 1)} {ages.has(1)} {seen.add(7)} {seen.add(7)}")
}
```

```output
1 6 6 true 3 21
al 41
71 -1 true true false
```

Pitfalls:

- A `V` that moves (`Vec`, ..) has no `get`/`get_opt`/`values()`: borrow the place with `&m[k]`. A value that is overwritten or removed is not destroyed.
- `m.get(k)` of a missing key is `0` for numbers, `bool` and pointers and panics for every other `V`.
- `for k in m.keys()` and `let ks = m.keys()` followed by `for` can fail with "cannot tell the element type": annotate `let keys: Vec[u32] = m.keys()`.
- Arrays `[T; N]` have no `.len()`; remember the size in a `const`.
- `Vec` has no `iter()`; `map`/`filter` take a closure and return a new `Vec` (section 5.1).
- `v.push(x)` returns `bool` (false when allocation fails); you may ignore it.

```firn
#[derive(Eq, Hash)]
struct Cell { x: i32, y: i32 }

fn main() {
    var ages: Map[str, i32] = {"ann": 30}
    ages["bob"] = 41
    ages["ann"] += 1
    var walls: Set[Cell] = {}
    walls.add(Cell { x: 1, y: 2 })
    var hits: Map[(i32, i32), i32] = {}
    hits[(0, 1)] = 7
    let ann = ages["ann"]
    let wall = walls.has(Cell { x: 1, y: 2 })
    let at = (0, 1)
    println(f"{ann} {ages.get_opt("eve").is_some()} {wall} {hits[at]}")
}
```

```output
31 false true 7
```

```firn-error
// error: a 'Map' or 'Set' key needs eq and hash, 'Id' has none
struct Id { n: i32 }

fn main() {
    var m: Map[Id, i32] = {}
    m[Id { n: 1 }] = 2
}
```

### 11.1 Text keys: `Dict`

```firn
import std.dict

fn main() {
    var d: Dict[i32] = dict_new[i32]()
    defer dict_free[i32](&d)
    var words = "to be or not to be".split_whitespace()
    for w in words { dict_inc[i32](&d, w, 1) }
    println(f"{dict_get[i32](&d, "to")} {dict_get[i32](&d, "or")}")
}
```

```output
2 1
```

### 11.2 Slices: `v[a..b]` instead of passing start and length

`v[a..b]`, `v[a..=b]`, `v[..b]`, `v[a..]` and `v[..]` (and the Python spelling `v[a:b]`) make a VIEW of a `Vec[T]`: no copy, same storage, `len()` is the window length, and `for x in w`, `w[i]`, `w.len()` work on it. `s[a..b]` on a `str` is the same for bytes (needs `import std.str`). Bounds are clamped to the length (a bound past the end does not panic). Rules:

- Pass a view like any `Vec`: `let w = v[a..b]` then `f(&w)`. `f(&v[a..b])` works too.
- A view is read-only in practice: never `push` to it, never `vec_free` it. Free the original `Vec`, not the view.
- So a parser takes `&Vec[u8]` or `str` plus a position, and a sub-parser gets `data[off..off + n]` instead of `(data, off, n)`.

```firn
import std.str

fn sum(v: &Vec[u8]) -> i32 {
    var total = 0
    for x in v { total += x as i32 }
    return total
}

fn main() {
    var bytes = Vec[u8].new()
    for i in 0..10 { bytes.push(i as u8) }
    let mid = bytes[2..5]
    let tail = bytes[7..]
    let upto = bytes[..=3]
    println(f"{mid.len()} {sum(&mid)} {sum(&tail)} {upto.len()}")
    var off: usize = 0
    while off < bytes.len() {
        let end = if off + 4 < bytes.len() { off + 4 } else { bytes.len() }
        let chunk = bytes[off..end]
        println(f"chunk {chunk.len()} {sum(&chunk)}")
        off += 4
    }
    let text = "hello world"
    println(f"{text[..5]}|{text[6..]}")
}
```

```output
3 9 24 4
chunk 4 6
chunk 4 22
chunk 2 17
hello|world
```

`v.chunks(n)` and `v.windows(n)` give the pieces as an iterator (section 7.1).

## 12. Common std modules

### 12.1 Console, input, parse

```firn
// stdin: 41\nfirn
fn main() {
    let n = int.parse(readln())
    let name = readln()
    println(f"{n + 1} {name}")
    let eof = readln()
    println(f"[{eof}] {eof.is_empty()}")
}
```

```output
42 firn
[] true
```

`readln()` returns one line without the newline, `""` at end of input. `int.parse` of bad input exits with 101; for user input prefer `int.parse(s) catch -1` or `int.try_parse`.

### 12.2 Time and sleep

```firn
fn main() {
    let t0 = time.millis()
    time.sleep_ms(20)
    let elapsed = time.millis() - t0
    println(f"{elapsed >= 20}")
    let now = time.now_unix_ms()
    let dt = time.civil_from_unix(now)
    println(f"{dt.year >= 2026}")
}
```

```output
true
true
```

`time.millis()` is monotonic `u64` ms, `time.micros()`, `time.monotonic_ns()`; `time.now_unix_ms()` is wall time (`i64`).

### 12.3 Math

```firn
fn main() {
    let x: f64 = 2.0
    println(f"{x.sqrt():.4f} {x.pow(10.0)} {x.floor()} {(0 - 5).abs()} {7.min(3)} {15.clamp(0, 10)}")
    println(f"{math.sqrt(16.0)} {math.sin(0.0)}")
}
```

```output
1.4142 1024 2 5 3 10
4 0
```

### 12.4 Files

`fs.read_text(path)`, `fs.write_text(path, s)`, `fs.append_text`, `fs.exists`, `fs.remove`, `fs.mkdir` return error unions (`FsError`) except `exists`; handle them with `catch`.

```firn
fn main() {
    let path = "/tmp/firn-llmdoc-demo.txt"
    fs.write_text(path, "one\ntwo\nthree\n") catch 0
    let text = fs.read_text(path) catch ""
    let lines = text.split("\n")
    var count = 0
    var words: usize = 0
    for line in lines {
        if line.is_empty() { continue }
        count += 1
        words += line.split_whitespace().len()
    }
    println(f"{count} {words} {fs.exists(path)}")
    fs.remove(path) catch false
    let missing = fs.read_text("/nonexistent/x") catch "none"
    println(missing)
}
```

```output
3 3 true
none
```

### 12.5 JSON

The parser fills a flat node array; read nodes by handle (`u32`). `jsonstr.parse` takes the text and returns `false` if it is not JSON; `json.json_parse` takes a raw pointer and a length and says what was wrong.

```firn
fn main() {
    let text: str = "{\"name\": \"firn\", \"version\": 3, \"tags\": [\"fast\", \"safe\"]}"
    var doc: json.Json = json.json_new()
    defer json.json_free(&doc)
    let parsed = jsonstr.parse(&doc, text)
    if !parsed {
        println("invalid json")
        return
    }
    let root: u32 = json.json_root(&doc)
    let name: u32 = jsonstr.get(&doc, root, "name")
    let version: u32 = jsonstr.get(&doc, root, "version")
    let tags: u32 = jsonstr.get(&doc, root, "tags")
    println(jsonstr.string(&doc, name))
    println(f"{json.json_int(&doc, version)} {json.json_count(&doc, tags)}")
    println(jsonstr.string(&doc, json.json_child_at(&doc, tags, 1)))
}
```

```output
firn
3 2
safe
```

For a struct of your own, `#[derive(Json)]` writes both directions. `T.from_json(text)` returns an error union (bad text, missing field, wrong type, number out of range); unknown members are ignored. It exists for a non-generic struct whose fields are integers, floats, `bool`, `str` or such structs declared in the same file.

```firn
#[derive(Json)]
struct Point { x: i32, y: i32 }

fn main() {
    let p = Point { x: 1, y: 2 }
    let q = Point.from_json(p.to_json()) catch Point { x: 0, y: 0 }
    println(f"{p.to_json()} {q.y}")
}
```

```output
{"x":1,"y":2} 2
```

### 12.6 HTTP

```firn
// build-only
import net.web

fn main() {
    var body: rt.Buf = rt.buf_new()
    defer rt.buf_free(&body)
    let status: u32 = web.get("http://127.0.0.1:8080/health", &body)
    if status == 0 {
        println("no answer")
        return
    }
    println(f"{status} {rt.buf_len(&body)}")
    println(rt.buf_str(&body))
}
```

`web.get` returns the HTTP status (any status, 404 included) or `0` when there was no answer; `web.post_json(url, payload, &body)`, `web.download(url, path)`. A server: `docs/BOOK/cookbook/http-server.md`.

### 12.7 Threads and jobs

```firn
import std.thread
import std.sync

static HITS: Atomic[i64] = Atomic[i64].new(0)

fn main() {
    let answer = thread.spawn(|| 6 * 7)
    println(f"{answer.join()}")
    let total = Mutex[i64].new(0)
    thread.scope(|s| {
        for i in 0..4 {
            s.spawn(|| {
                for j in 0..1000 {
                    HITS.add(1)
                    with g = total.lock() { g.value += 1 }
                }
            })
        }
    })
    println(f"{total.lock().value} {HITS.load()}")
}
```

```output
42
4000 4000
```

* `thread.spawn(body)` gives a handle, `join()` the result. `thread.scope` joins everything started with `s.spawn` before it returns, so those closures may borrow what outlives the call.
* Write the closure at the call (or name a function). Owners are moved into a detached thread; a closure that changes a captured variable is rejected: use `Mutex[T]` or `Atomic[T]`.
* `std.sync`: `Mutex`, `RwLock`, `Atomic`, `Once`, `Arc`, `Channel[T]` (`send`, `recv() -> Option[T]`). A guard unlocks at the end of its scope; `g.value` is the protected place.
* A `static mut` that two threads reach without a lock is reported (`shared between threads`, `--race=warn|error|off`).
* A `Gc[T]`, a `RefCount[T]` or a struct holding one cannot be handed to a thread, a job, a pool or a channel (`cannot be sent to another thread`): send plain values or an `Arc`.
* For data-parallel loops there is `import jobs.jobs` (`docs/JOBS.md`); `thread_start(kind, arg)` with `__thread_work` is the raw primitive below all this. Details: `docs/THREADS.md`.

### 12.8 fUi style sheet (.fss)

Design values (colours, radius, shadow, glow, hover look, transitions) live in one `.fss` file, structure stays in code. The reader is `fui.fss`; it fills the `sheet.Sheet` a `fui.app` window already owns. Selectors: widget kind (`button`), `.class`, `#id`, `:hover :active :focus :disabled :selected`, one descendant (`#sidebar .item`), comma groups. Variables: `--accent: #7c5cff;` then `var(--accent)` (define before use). Errors carry line and column; a file with errors keeps the previous sheet on reload.

```firn
import std.rt
import fui.sheet
import fui.style
import fui.fss.fss_load
import fui.fss.fss_report

fn main() -> i32 {
    var ld: fss_load.Loader = fss_load.loader_new()
    var sh: sheet.Sheet = sheet.sheet_new()
    let src: str = ":root { --accent: #7c5cff; }\n.card { background: #1b1d29; border-radius: 12px; transition: 160ms ease-out; }\n.card:hover { glow: var(--accent); }\n"
    let rules: usize = fss_load.load(&ld, src, &sh)
    if rules != 2 || fss_report.report_total(fss_load.report_of(&ld)) != 0 {
        return 1
    }
    let card: *mut style.Style = sheet.decl_style(sheet.sheet_decl(&sh, 0))
    unsafe {
        if (*card).radius != 12 as u16 {
            return 2
        }
    }
    fss_load.loader_free(&ld)
    return 0
}
```

In an app: `fss_app.attach(a, &live, "app.fss")` (needs `#[allow_escape]` on `main`), then `fss_app.cls(a, node, "card")` / `fss_app.ident(a, node, "sidebar")` after creating a node. The window reloads the file when it changes. Properties: `background` (colour, token name like `accent`, `linear-gradient(135deg, c0, c1)`, `transparent`), `color`, `border`, `border-radius`, `padding`, `opacity`, `box-shadow`, `glow`, `font-size`, `font-weight`, `font-style`, `letter-spacing`, `line-height`, `text-align`, `text-shadow`, `width`, `height`, `transition`, `transform`. Unknown properties and `@` rules are errors, not silently ignored. Details: `docs/fui-style.md`.

## 13. Ownership, moves, loans (what the compiler really checks)

There is no lifetime syntax; the compiler tracks moves and views inside a function. Rules:

1. `Vec[T]` and `rt.Buf` are move-only. Using a value after it moved is an error: `let w = v`, `take(v)`, `",".join(v)`, `return v`, storing it in a struct field all move.
2. A moved variable becomes usable again after you assign a new value to it (`v = Vec[i32].new()`).
3. Moving inside a loop body a value that was declared outside the loop is an error ("moved inside a loop"); create it inside the loop or restructure. `x = f(x)` is fine: the same statement gives `x` a new value.
4. No partial moves: `let it = h.items` (field out of a struct) is an error; move the whole struct or pass `&`/`inout`.
5. Parameters: `x: T` by value (moves a `Vec`), `x: &T` read-only loan, `x: inout T` mutable loan. The call site writes `&x` for `&T` and `inout x` for `inout T`. Writing through `&T` is an error.
6. `&T` may be a struct field, a result or a type argument (`Vec[&Point]`); it is read-only there (no write, no `push` through it). The value keeps its owner: using it after the owner was freed, moved, could grow or left its scope is an error. No lifetime syntax; a helper's result is followed through its body.
7. Scalars, `str`, tuples/structs of scalars and `Option` of scalars are copied freely.
8. `str` values are views: a `str` made from a `rt.Buf` (`rt.buf_str(&b)`) is valid only while the buffer is alive and unchanged. The same holds for a slice `v[a..b]` and an address `&v[i]`. Using such a view after the owner was freed, could grow (`push`, `buf_str_push`, ..) or moved is an error (`the view 's' is used after 'v' could grow`): take the view again after the change, or copy the data out first.
9. Strings, structs and `Vec` memory is garbage-collected or freed deterministically by the compiler: there is no `free`, `drop` call or `Box`/`Rc` to write in ordinary code.

```firn
fn count(v: &Vec[i32]) -> usize { return v.len() }
fn consume(v: Vec[i32]) -> usize { return v.len() }

fn main() {
    var v = Vec[i32].new()
    v.push(1)
    let a = count(&v)
    let b = count(&v)
    let n = consume(v)
    v = Vec[i32].new()
    v.push(2)
    println(f"{a} {b} {n} {v.len()}")
}
```

```output
1 1 1 1
```

```firn-error
// error: use of moved value 'v'
fn consume(v: Vec[i32]) -> usize { return v.len() }
fn main() {
    var v = Vec[i32].new()
    let n = consume(v)
    v.push(2)
}
```

```firn-error
// error: is moved inside a loop
fn main() {
    var v = Vec[str].new()
    v.push("a")
    for i in 0..3 {
        let s = ",".join(v)
    }
}
```

```firn-error
// error: the view 'first' is used after 'v' could grow
fn main() {
    var v = Vec[i32].new()
    v.push(1)
    let first = v[0..1]
    v.push(2)
    println(f"{first[0]}")
}
```

```firn-error
// error: cannot write through the read-only reference parameter 'a'
struct A { n: i32 }
fn f(a: &A) { a.n = 5 }
fn main() {
    var a = A { n: 1 }
    f(&a)
}
```

```firn
struct Point { x: i32 }
struct Holder { p: &Point }

fn larger(a: &Point, b: &Point) -> &Point {
    if a.x > b.x { return a }
    return b
}

fn main() {
    let a = Point { x: 1 }
    let b = Point { x: 2 }
    let h = Holder { p: larger(&a, &b) }
    println(f"{h.p.x}")
}
```

```output
2
```

```firn-error
// error: is used after 'v' could grow
fn head(v: &Vec[i32]) -> &i32 { return &v[0] }
fn main() {
    var v = Vec[i32].new()
    v.push(1)
    let first = head(&v)
    v.push(2)
    println(f"{*first}")
}
```

`join` takes the whole `Vec[str]`. To keep the parts, rebuild them or join before moving. The rest of the std string methods (`split`, `trim`, ..) take `str` views and move nothing.

## 14. Raw pointers and `unsafe`

`*T` and `*mut T` are raw pointers (C-like). Ordinary code does not need them; they appear in `fn(*T) -> bool` callbacks, in the std `vec_*` helpers, in FFI and in kernel code.

Which memory style to use in new code, first match wins:

1. Owned values: `Vec`, `Map`, structs, lent out as `&T` / `inout T` (section 13). The compiler checks moves and views, and there is no collector pause.
2. Objects that point at each other (graphs, entities, trees with parent links): keep them in one `Vec` and refer to them by index or id. If ids are reused, store a generation next to the index.
3. `gc class` / `Gc[T]` when the lifetime is really shared or cyclic and a collector pause does not matter, such as user interface state.
4. Raw pointers with `rt.heap_alloc` / `rt.heap_free` only for FFI, devices, kernel code, or a hot path where a measurement shows that 1 or 2 is too slow. Keep them in one small module with a safe interface and say why in a comment.

Existing raw-pointer code moves over when it is being reworked anyway. The checks cover safe code only: inside `unsafe` the program answers for itself, and there is no formal proof of the checker (`docs/SAFETY.md` lists what is guaranteed and what is not).

- Dereferencing (`*p`, `*p = v`), pointer casts (`x as *mut T`, `p as u64`), pointer arithmetic, indexing a pointer, calling an `unsafe fn` and `asm` need `unsafe { .. }` (or an `unsafe fn`). So does handing a raw pointer to a `&T` parameter or a `*self` method. Without it the program does not compile (only its own files are checked, not libraries and dependencies; `--unsafe=warn` turns it down for code being moved over).
- `p.field` on a pointer to a struct works without an explicit deref.
- A raw pointer to a local must not outlive its frame: returning or storing it in a longer-lived place is a compile error (`#[allow_escape]` on the function disables the check). Passing the address of a local to an `extern fn` is the same error; put `#[allow_escape]` in front of the `extern fn` if it only uses the address during the call.
- Cast precedence: `as` binds tighter than prefix operators. Write `(&x) as *mut i32` and `(*p) as u64`.

```firn
struct Node { val: i32 }

unsafe fn inc(p: *mut Node) { p.val += 1 }

fn main() {
    var n = Node { val: 1 }
    unsafe { inc(&n) }
    var x: i32 = 5
    unsafe {
        let p = (&x) as *mut i32
        *p = 6
    }
    println(f"{n.val} {x}")
}
```

```output
2 6
```

```firn-error
// error: escapes through the return value
fn leak() -> *mut i32 {
    var x: i32 = 5
    unsafe { return (&x) as *mut i32 }
}
fn main() {}
```

## 15. C#-style aliases

snake_case is the standard. PascalCase calls are rewritten to the snake_case name by a source pass, so C# habits compile: `x.ToString()`, `list.Add(1)`, `s.Trim().Split(" ")`, `Console.WriteLine(s)`, `Math.Sqrt(x)`, `File.ReadAllText(p)`, `Convert.ToInt32(s)`, `Thread.Sleep(ms)`, `int.Parse(s)`. Prefer the snake_case spelling in new code. Also: `Math.Abs/Min/Max/Clamp` (every number type), `string.Join(sep, parts)`, `Convert.ToString(x)`. Details: `docs/PRELUDE.md`.

```firn
fn main() {
    var list = Vec[int].new()
    list.Add(3)
    list.Add(1)
    list.Sort()
    Console.WriteLine(f"{list.Count} {Math.Max(2, 9)} {int.Parse("5")}")
}
```

```output
2 9 5
```

## 16. Tests, build, run, tools

```firn-test
import std.testkit

fn add(a: i32, b: i32) -> i32 { return a + b }

#[test]
fn adds_numbers() {
    testkit.assert_eq[i32](add(2, 3), 5)
}

#[test]
fn compares_text() {
    testkit.assert_eq_str("fi" + "rn", "firn")
}
```

A test with parameters is a **property test** (Linux): `firnc --test` runs it on 100 made up inputs (integers with
edge values, `bool`, floats, `char`, `str`, arrays, tuples, `Vec`, structs, enums), shrinks a failing one to the
smallest input and prints the command that replays it. `firnc --test-contracts x.fi` does the same with no test
written, for every pure function with `requires` / `ensures`. Details: docs/PROPERTY-TESTS.md.

```firn-test
import std.testkit

#[test]
fn adding_commutes(a: i32, b: i32) {
    testkit.assert_true((a +% b) == (b +% a), "commutes")
}
```

| Command | Meaning |
|---|---|
| `firn run x.fi [args]` | compile (cached) and run; `firn run DIR` runs a package |
| `firn build x.fi -o out` / `firn build DIR` | executable; `--opt-level=dev\|dev-fast\|release-safe\|release-fast` |
| `firn check x.fi` | parse and type check only (about 0.2 s): use it after every edit |
| `firn test [x.fi]` | run `#[test]` functions (TAP output) |
| `firn fmt -c x.fi` / `-w` | check / rewrite formatting |
| `firn new NAME` / `firn new cli NAME` / `firn new --list` | new project |
| `firn doc std.time` / `firn doc --search TEXT` | API docs of a std module |
| `firn eval 'expr'`, `firn repl` | try an expression |
| `firn guide` / `firn guide closures` / `firn guide 6.2` | this reference, one section at a time |
| `firn explain F0301` | cause, wrong and right example of a diagnostic code (`firn explain` lists all) |
| `firn fix x.fi` / `--dry-run` | apply the safe edits the compiler suggests |
| `firn mcp` | MCP server over stdio for AI tools: `check`, `run`, `explain`, `doc`, `guide` |
| `firnc --diag=json x.fi` | one JSON object per diagnostic: `code`, `message`, `spans`, `edits` |
| `firnc x.fi -o out` | compiler only; needs `FIRNLIB=<repo>/lib` unless started through `firn` |
| `firnc --lsp` | language server (VS Code extension `editors/vscode-firn`) |

Every message starts with a stable code (`error[F0301]: unknown name 'y'`). When a message is unclear, ask
`firn explain <code>` before guessing. An MCP client is set up with the command `firn` and the argument `mcp`.

Build levels: `dev-fast` (default of `firn run`) and `release-safe` check arithmetic overflow and array bounds and panic with a message and exit code 101; `release-fast` removes the checks. Panics (bounds, overflow, divide by zero, bad `int.parse`) exit with code 101. After the message, stderr lists the call stack (`  at <function> (<file>:<line>)`, inlined functions included) in every level except `release-fast`.

Try snippets in the browser playground (`docs/PLAYGROUND.md`): editor, Run (Ctrl+Enter), live compiler errors, completion for the prelude and std modules.

## 17. Common mistakes coming from Rust, C# and Python

| You write | Firn says / does | Write instead |
|---|---|---|
| `let x: Vec<i32> = Vec::new();` | `<` is a comparison | `let x = Vec[i32].new()` |
| `Vec::new()`, `String::from(..)`, `Box::new(..)` | no `::` on types, no `String`/`Box` | `Vec[i32].new()`, `str` literals |
| `fn f(x: &mut T)` | `&mut` does not exist | `fn f(x: inout T)`, call `f(inout x)` |
| `return Ok(v)` / `return Err(e)` | `Ok`/`Err` are patterns only | `return v`, `return E::Variant` |
| `let v = r?;` on a `Result` | `?` is for `Option[T]` only | `let v = try r` |
| `println!("{}", x)` | no macros | `println(f"{x}")` |
| `println(x)` with a number | `println` takes `str` | `println(f"{x}")` or `println(x.to_str())` |
| `v.get(i)` with an `i32` variable | `get` takes `usize` | `v.get(i as usize)`, `v[i]`, or `for x in v` |
| `let o = None` | `None` needs the element type from the context | `let o: Option[i32] = None` or `opt_none[i32]()` |
| `impl Trait for T { }` with `self` | interfaces use `*self` | `impl Shape for Sq { fn area(*self) -> f64 { .. } }` |
| `struct P { pub x: i32; }`, `var x: i32` in a field | fields are `name: T,` | `struct P { x: i32, y: i32 }` |
| `int x = 5;`, `string s = "a";` | C-style declarations | `let x: int = 5`, `let s: string = "a"` |
| `for (int i = 0; i < n; i++)` | no C `for` | `for i in 0..n { .. }` |
| `while (x < 3)`, `if (c)` | parentheses are not syntax | `while x < 3 { .. }` |
| `cond ? a : b` | not an operator | `if cond { a } else { b }` |
| `null`, `None`, `nil` | no null | `Option[T]` or `""` / `0` |
| `try { .. } catch (e) { .. }` | no exceptions | error unions, `catch` |
| `new Foo()`, `Foo()` | no constructors | `Foo.new()` in `impl Foo`, or a struct literal |
| `list.Count`, `s.Length` | allowed (alias) but prefer | `v.len()`, `s.length()` |
| `s[0]` on `str` | no char indexing | `s.char_at(i)` (characters), `s.substring(start, count)` (bytes); a byte window is `s[1..3]` (section 11.2) |
| `v.chunks(n)`, `v.windows(n)`, `v[a..b].to_vec()` | not available | a `while off < v.len()` loop with `v[off..end]` (section 11.2) |
| `b'0'`, `b'a'..=b'z'` | works (ASCII only) | an untyped integer literal |
| `lambda x: x + 1` / `\|x\| x + 1` without context | an untyped parameter needs a known `fn` type | type it: `let f = \|x: i32\| x + 1` or `let f: fn(i32) -> i32 = \|x\| x + 1` |
| `x = y = 0`, `i++` inside an expression | statements only | separate lines |
| `a, b = b, a` | needs parentheses | `(a, b) = (b, a)` |
| `print(1, 2)` | `print` takes one value | `print(f"{a} {b}")` |
| `import os` / `use std::..` | Firn imports | `import std.fs` (or use `fs.` directly) |
| `sorted(v)`, `v.sort_by(..)` | `sort` only for scalars | `vec_sort_by[T](&v, \|a, b\| a.k < b.k)` |
| `v.remove(i)` | method is `remove_at` | `v.remove_at(i)` |
| `s.split(',')` with a char | separator is a `str` | `s.split(",")` |
| `a += 1` on a `let` | immutable | declare with `var` |

### 17.1 More things that do not exist (each verified)

```firn-error
// error: generic function 'opt_none' needs type arguments
fn main() {
    let o = None
}
```

```firn-error
// error: is already declared
fn f(a: i32) -> i32 { return a }
fn f(a: str) -> i32 { return 1 }
fn main() {}
```

```firn-error
// error: argument 1 of 'Vec__i32.get' has type i32, expected usize
fn main() {
    var v = Vec[i32].new()
    v.push(5)
    let x: i32 = 1
    println(f"{v.get(x)}")
}
```

```firn-error
// error: function 'print' expects 1 argument(s), found 2
fn main() {
    let a = 1
    print(a, a)
}
```

Runtime panics (overflow, bounds, division by zero, bad `int.parse`) print `panic: ..` and exit with code 101:

```firn
// exit: 101
fn main() {
    var x: i32 = 2147483647
    x += 1
    println(f"{x}")
}
```

## 18. Checklist before you answer

1. Every `if`/`while`/`for` has `{}`; no parentheses around conditions; no semicolons needed.
2. Generic types written with `[]`; `Vec[T].new()` has its type argument.
3. Output uses `println(f"..")` with plain names or simple expressions in holes (no quotes, no braces).
4. Every fallible call (`parse`, `fs.*`, `web.get` returns a status) is handled with `catch`/`try`/a check.
5. `Vec`/`Buf` values are not used after being passed by value; pass `&v`.
6. `.len()` is `usize`; cast with `as` before mixing with `i32`.
7. Run `firn check file.fi` (or the playground) and fix the FIRST error first; later errors are often consequences.
8. If a function or method is not listed here, read `lib/std/*.fi` or `firn doc`; do not invent names.
