# Closures and collection methods

A closure is a value of type `fn(A) -> R`. It may use names from the surrounding function; the values are copied in when the closure is created.

```firn
import std.vec

fn make_adder(n: i32) -> fn(i32) -> i32 {
    return |x: i32| x + n
}

fn main() -> i32 {
    let k = 3
    let times = |x: i32| x * k               // result type comes from the body
    let add5 = make_adder(5)
    var v: Vec[i32] = vec_new[i32]()
    v.push(1)
    v.push(2)
    let w = v.map(|x| x * k)                 // parameter type comes from Vec[i32]
    let big = v.filter(|x| x > 1)
    if v.any(|x| x > k) { return 1 }
    return times(2) + add5(1) + w.len() as i32 + big.len() as i32 + v.sum()
}
```

| | Firn | Rust | C# |
|---|---|---|---|
| closure | `\|x\| x * k` | `\|x\| x * k` | `x => x * k` |
| capture | by value (copy) | by reference, `move` copies | by reference |
| type | `fn(i32) -> i32` | each closure has its own type (`impl Fn`) | `Func<int, int>` |
| map / filter | `v.map(f)`, `v.filter(p)` | `v.iter().map(f)` | `v.Select(f)`, `v.Where(p)` |
| find | `v.find(p)` -> `Option[T]` | `v.iter().find(p)` | `v.FirstOrDefault(p)` |

Rules in short:
* A capturing closure lives on the GC heap; a closure that captures nothing costs no allocation. Under `profile kernel` and in `#[no_gc]` code a capturing closure is refused.
* Captured values are copies and cannot be assigned inside the closure. To share state, capture a pointer: `let c: *mut i32 = &counter`.
* Parameters may stay untyped where the expected `fn(..)` type is known (argument of a function or method, `let f: fn(i32) -> i32 = |x| x + 1`, `return`).
* The callbacks of `std.vecmethods` get the element by value. A struct element type opts in with `impl Elem for Row { fn is_elem(*self) -> bool { return true } }`.
* `map` keeps the element type. For another type write the comprehension: `let s: Vec[i64] = [x as i64 * 2 for x in v]`.
