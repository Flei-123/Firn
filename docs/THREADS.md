# Threads

`std.thread` starts threads with closures, `std.sync` shares data between them and
`--race` reports a `static mut` that two threads can reach without a lock. Both
compilers behave the same.

## Starting and joining

```firn
import std.thread

let t = thread.spawn(|| 6 * 7)      // Thread[i32]
println(t.join())                   // 42
```

`thread.spawn(body) -> Thread[R]` for a body with a result, `Task` for one without;
`join()` waits and gives the result. A handle has one owner and `join` consumes it.
A thread that is never joined runs on until the program ends.

`thread.scope(|s| { .. s.spawn(|| ..) .. })` joins every thread started with
`s.spawn` before it returns, so those threads may borrow what outlives the call.

The closure has to be written at the call, or be the name of a function. A stored
function value is refused: its record may live on the heap of the parent.

## What a thread closure captures

| capture | `thread.spawn` | `s.spawn` |
|---|---|---|
| plain value | copied | borrowed if declared outside the scope body, else copied |
| owner (`Vec`, `Arc`, `Channel`, struct with `drop`) | moved | borrowed if declared outside the scope body, else moved |
| changed variable | error | borrowed if declared outside the scope body (it has to be a `Mutex` or `Atomic`), else error |

* "Declared inside the scope body" includes every local of a function that is handed
  the `*ThreadScope`: it dies before the join.
* A moved value is dropped once, when the thread ends.
* A closure cannot move a capture out again; pass the value to a function that takes
  `&T`, or call its methods.
* A view (`str` or slice into a local buffer) cannot go to a detached thread:
  `'s' looks into 'b' and cannot be sent to another thread`.
* `Gc[T]` values and `gc` closures cannot be sent to a thread.

The record of the closure lies outside the collected heap (`thread.record_alloc`) and
is released by the thread that runs it; with the collector it is a root meanwhile.

## Sharing: `std.sync`

| type | use |
|---|---|
| `Mutex[T]` | `lock()` gives a guard; `g.value` is the protected place |
| `RwLock[T]` | `read()` (many, read only) or `write()` (one) |
| `Atomic[T]` | integers and `bool`: `load store swap add sub compare_exchange` |
| `Once[T]` | `get_or_init(make)` runs `make` once and returns `*T` |
| `Arc[T]` | shared ownership: `clone()`, `get() -> *T`, `count()` |
| `Channel[T]` | bounded queue: `new(cap) clone send recv try_recv close len` |

A guard unlocks at the end of its scope (`with g = m.lock() { .. }` or
`var g = m.lock()`). A guard that is only looked into, as in `m.lock().value`, is
released after the statement or condition.

All atomic operations are sequentially consistent; there is no weaker ordering.
`Mutex` and `Atomic` work as `static` with a constant start value:

```firn
import std.sync

static HITS: Atomic[i64] = Atomic[i64].new(0)
static LOG: Mutex[Vec[i32]] = Mutex[Vec[i32]].new(Vec[i32].new())
```

## Race check

`--race=warn` (default), `--race=error`, `--race=off`. Reported is a `static mut` of
the program's own files that a thread writes while another thread or `main` can reach
it, without a lock:

```
warning: 'N' is shared between threads and written without a lock
```

A static written only before the first thread starts is fine. The check follows calls
from `main` and from every thread start (`spawn`, `thread_start`, `pool`, `jobs`);
"locked" is lexical (between `thread_lock` and `thread_unlock`, or after a guard is
bound in the block). Of writes through pointers it sees only those reached through a
`static mut` itself (`*(P as *mut u64) = 1`). It is not a proof: a clean run does not
mean there is no race.

## Raw pointers

A raw pointer (also inside a struct or a closure) reaches a thread only from inside
`unsafe`: the hand-over is where the program takes responsibility for what both
threads do with the memory.

## The primitives below

`thread_start(kind, arg)` / `__thread_work`, `thread_wait`, `thread_lock`,
`thread_unlock` and `__atomic_*` stay for code that works on raw addresses. On
Windows see `docs/WINDOWS_THREADS.md`; the channel underneath `Channel[T]` is
`docs/CHAN.md`.
