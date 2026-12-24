# Error unions `E!T` in Firn

Reference: `SPEC.md` §5.1 (contract) and §14.1.error_unions (representation and limits).
Code: `compiler/src/errors/` and `compiler/src/lower_errors/` (firnc0), `lib/firnc1/err*.fi`,
`errview.fi`, `errshape.fi`, `errentry.fi` and `errpat.fi` (firnc1), `lib/std/errshow.fi`.

## 1. What for

Everything that may fail without the program crashing needs a return path for expected errors.
Firn uses a union of *error code* and *success value*: no unwinding, no hidden cost on the success path.

## 2. Language surface

### 2.1 Error set

```firn
error FileError { Denied, NotFound(str) }
error AppError { Config, File(FileError) }
```

Top level only. Codes are handed out in declaration order from `1`; `0` means "no error".
A variant may carry data, like an enum variant. The set name is a type (the bare error value).

`==` / `!=` compare two values of one set. A set that carries data can only be compared
against a variant without data; otherwise use `match`.

### 2.2 The union

`E!T` is a type (return, variable, parameter, field). `E!()` has no success value: the end of the
body and a bare `return` mean success.

### 2.3 `return` converts implicitly

`return value` is success, `return E::Variant(..)` is the error. The same conversion applies at a
typed `let`, an assignment, a struct literal field and an argument. `Ok`/`Err` are patterns only.

### 2.4 `try`

`try f()` yields the success value or returns the error. The function has to return a union of the
same set, or of a set with exactly one variant whose only payload is the other set; that variant
then carries the cause (`AppError::File(FileError::Denied)`).

### 2.5 `catch`

```firn
let a = f() catch 0                    // a value
let b = f() catch |e| explain(e)       // the error bound
let c = f() catch |e| { log(e)  0 }    // a block: ends with a value or leaves
let d = f() catch return 1             // also `catch break`, `catch continue`
```

`catch` binds more weakly than any operator. A handler of an `E!()` call is any block.

### 2.6 `match`

```firn
match f() {
    Ok(v) => ..,
    Err(FileError::NotFound(path)) => ..,
    Err(e) => ..,
}
```

`Ok(p)` and `Err(p)` work wherever patterns do (`match`, `if let`, `while let`, `let .. else`),
and the exhaustiveness check names what is missing (`Err(FileError::Denied)`).

### 2.7 Printing and `main`

`f"{e}"` prints the variant and its data (`FileError::NotFound("a.txt")`); no `derive` needed.
`main` may return `E!()` or `E!i32`: an error is printed as `error: ..` to stderr, exit code 1.

### 2.8 `E!T` must not be discarded

A call whose union nobody looks at is a compile error.

## 3. Representation

```text
error IoError { NotFound, Closed }      IoError       struct { __err: u32 }
                                        IoError!i32   struct { __err: u32, __val: i32 }
error E { Bad(i64), Gone }              E             enum with tag = code (1, 2)
                                        E!i32         __err, __val, payload of E over them
```

`__val` lies at `round_up(4, align(T))`. `__err == 0` means success. The error value always starts
at offset 0 of the union, so `try`, `catch` and `Err(e)` copy the first `size_of(E)` bytes.
Sets without data have the layout and machine code they had before variants could carry data.

A union is an ordinary struct: ABI, register allocation and code generation carry it unchanged.
`match` and `drop` see it through an enum view (tag 0 = `Ok`), so only the live part is dropped.

## 4. Limits

No inferred error set (`!T` without `E`), no union of error sets. `Ok`/`Err` are not values and
there is no `.is_ok()`. A union over a struct success type, or over a set with data, cannot be a
struct field.
