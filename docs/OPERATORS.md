# Operator overloading

Operators on a struct operand call a method of the left operand. There is no interface to implement: a plain `impl T { fn add(*self, o: T) -> R }` is enough. Both compilers (firnc0 `compiler/src/operators.rs`, firnc1 `lib/firnc1/opsugar.fi`) apply the same rules.

| Source | Method | Result |
|---|---|---|
| `a + b` `a - b` `a * b` `a / b` | `add` `sub` `mul` `div` | result type of the method |
| `a % b` `a & b` `a \| b` `a ^ b` `a << b` `a >> b` | `rem` `bitand` `bitor` `bitxor` `shl` `shr` | result type of the method |
| `a += b` (`-=` `*=` ... `<<=`) | `add_assign` (`sub_assign` ...), else `a = a + b` | the target |
| `a[i]` | `index_ref` (a place), else `index` | result of the method |
| `a[i] = v` | `set_index` (with `index_ref`: a write through the place) | none |
| `-a` | `neg` | result type of the method |
| `a == b` / `a != b` | `eq` (`!=` negates it) | `bool` |
| `a < b` `a <= b` `a > b` `a >= b` | `cmp` | method returns `i64` (negative, 0, positive), compared with 0 |

Rules:
- `index_ref(*mut self, k) -> *mut V` gives a place: `a[i] += v` and `&a[i]` work on it. Without it `a[i] op= v` is `a.set_index(i, a.index(i) op v)` with `i` evaluated once.
- Only struct operands (not `str`). Integer, float and pointer operands keep the built-in meaning.
- The right operand has whatever type the method declares (`fn mul(*self, k: i64) -> V2` gives `v * 3`).
- A struct without the method keeps the old error; a wrong operand type is an ordinary argument error.

Receivers that are not variables work: `(a + b) * c` with `fn mul(*self, k: V) -> V` places `a + b` in a hidden temporary and passes its address, so `let t = a + b` is no longer needed (round 90).

`a[i]` needs the type of `a`, so it is expanded after a type probe: firnc0 `compiler/src/opexpand.rs`, firnc1 `lib/firnc1/indexsugar.fi`.

Tests: `tests/7641_operator_and_index_methods.fi`, `tests/6821_method_chain_temps.fi`, `tests/diff/op_overload_*.fi`, `tests/diff/neg_op_*.fi`.
