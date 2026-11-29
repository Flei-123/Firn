# 3. Control flow

```firn run
import std.io

fn classify(n: i32) -> str {
    if n < 0 {
        return "negative"
    } else if n == 0 {
        return "zero"
    }
    return "positive"
}

fn main() {
    var sum: i32 = 0
    for i in 1 as i32..6 as i32 {
        sum = sum + i
    }
    var n: i32 = 3
    while n > 0 {
        n = n - 1
    }
    io.print_line(io.fmt_string(f"{sum} {n}"))
    io.print_line(classify(0 - 4))
    io.print_line(classify(0))
    io.print_line(classify(9))
}
```

```output
15 0
negative
zero
positive
```

- `for i in a..b` is half-open: it runs from `a` up to `b - 1`.
- `if` conditions need no parentheses.
- A function needs a `return` on every path; the compiler tells you when one is missing.

## `if` as an expression

`if` produces a value wherever an expression stands: after `let` or `=`, behind `return`, as an argument, inside `+`. An `f"{...}"` hole may not contain braces, so bind the `if` to a `let` first.
`else` is required, each branch is one expression or a block whose last line is the value, and both branches have the same type (`str`, numbers, structs, tuples).
The `if` statement is unchanged; an `if` at the start of a line is always the statement.

```firn
fn kind(sum: i32) -> str {
    return if sum < 0 { "negative" } else { "positive" }
}

let label = if n > 100 { "big" } else if n > 10 { "mid" } else { "small" }
let text = if ok { f"done {n}" } else { "failed" }
```

```firn
let t = if n > 0 {
    let doubled = n * 2
    doubled + 1
} else {
    0
}
```

There is no `c ? a : b`.

## `match` as an expression

`match` produces a value too. Every arm is one expression or a block whose last line is the value; all arms have the same type and the arms must cover every case.

```firn run
import std.io

enum Shape { Dot, Sq(i32), Rect(i32, i32) }

fn area(s: Shape) -> i32 {
    return match s {
        Shape::Dot => 0,
        Shape::Sq(w) => w * w,
        Shape::Rect(w, h) => {
            let a = w * h
            a
        }
    }
}

fn label(n: i32) -> str {
    return match n {
        0 => "zero",
        _ => f"n = {n}",
    }
}

fn main() {
    io.print_line(io.fmt_string(f"{area(Shape::Rect(3, 4))} {area(Shape::Sq(5))}"))
    io.print_line(label(0))
    io.print_line(label(7))
}
```

```output
12 25
zero
n = 7
```

An arm may leave instead of yielding a value: `let n = match cmd { Cmd::Add(k) => k, Cmd::Stop => return -1 }`.
A `match` at the start of a line is still the statement (SPEC 14.1.types T1).
