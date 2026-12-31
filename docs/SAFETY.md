# Firn memory safety -- what is guaranteed and what is not

State: 31.12.2026 (closure bodies are walked and borrowing closures run at their calls; gc fields are followed through nested objects and every handle; closure captures and method receivers are followed; N19 E1 and E2 closed; firnc1 has the F0515 check); 26.12.2026 (wave 26: G29-G31, u64 constant folding, N13 and N17 narrowed); 23.12.2026 (`--borrow=strict` (B1-B5) is the default of firnc0 and firnc1; N8 and N9 closed by B5; `--send-check=on` follows helpers and rejects `RefCount` / `WeakRef`); 12.11.2026, `firnc` at main `e7fee583a` + safety3 (G15 and G21 on x86-64 Linux, aarch64 and Windows in every level, release-fast included; N3/N5/N6/N13 narrowed). Every claim below points to a test.
Green tests: `tests/47xx_safety_*.fi`, `tests/neg/47xx_safety_*.fi` (4730-4747, 4862-4866: r904/r905/r907, null guard 4733/4736-4739, constant zero divisor neg 4740/4741/4744, positive 4745, constant overflow neg 4746). Counts: G1-G32 plus the rules O1, O2 and O3 (B1-B5), all default; 18 non-guarantee rows, 6 of them closed. The open ones and what closing them would take are at the end.
Documented undefined behaviour (not green tests): `tools/safety/ub/*.fi`, recorded per build level in
`tools/safety/expected.txt`, checked with `bash tools/safety/run.sh` (exit 1 on any difference). `test.sh` section 149 runs it (plus `tools/safety/pe.sh`), so a change of behaviour shows up in the suite.

Reading guide: **C** = the compiler rejects the program, **P** = run-time panic (exit 101), **T** = hardware trap
(SIGSEGV 139 / SIGFPE 136, no message), **-** = nothing catches it (UB or implementation defined).

## Build levels

| level | flag | `+ - * / %`, narrowing `as` | array / `str` / `Vec` index | notes |
|---|---|---|---|---|
| dev | `--no-opt` | checked, P | checked, P | |
| dev-fast (CLI default) | `--opt-level=dev-fast` | checked, P | checked, P | |
| release-safe | `--opt-level=release-safe` | checked, P | checked, P | all optimiser passes, checks stay |
| release-fast | `--opt-level=release-fast` | **unchecked**, wraps / truncates (SPEC 13 `L9`) | **unchecked** | `/ 0` is a hardware trap |

Same program, all four levels (tests `4701`-`4706` run in dev, dev-fast, release-safe and expect 101; they are
skipped in release-fast by `// not_mode: opt`, except the guard tests 4732-4739). Measured behaviour in release-fast (`tools/safety/ub/`):

| case | dev-fast / release-safe | release-fast | probe |
|---|---|---|---|
| `i32::MAX + 1` | P | wraps (exit 7) | ub09 |
| `0usize - 1` | P | wraps | ub10 |
| `x / 0` | P | T (SIGFPE 136) | ub11 |
| `-i32::MIN` | P | wraps to MIN (exit 7) | ub14 |
| `1u32 << 40` | P | count modulo 32 (exit 8) | ub15 |
| `i32::MIN / -1` | P | wraps to MIN, `% -1` is 0 | tests `4815` |
| `300i64 as u8` | P | truncates (44) | ub12 |
| array index 4 of `[i32; 4]` | P | reads the stack, no check | ub06 |
| `str` index past the end | P | no check | ub07 |
| `Vec` index after `vec_free` | P (len is 0) | T (ptr is 0) | ub08 |

## Guarantees (a violation is C or P in every safe level)

| # | Guarantee | How | Proof |
|---|---|---|---|
| G1 | Constant array index out of range | C | neg `4720` |
| G2 | Index type must be `usize`, no signed index into arrays | C | neg `4726` |
| G3 | No uninitialised variable: `var x: T` without initialiser does not parse | C | neg `4727` |
| G4 | Run-time array / `str` / `Vec` index out of range | P | `4701`, `4702`, `4706`, `4101`, `4102` |
| G5 | Integer overflow of `+ - *`, unsigned underflow, `/ 0`, lossy narrowing cast | P | `4703`, `4704`, `4705`, `4444` |
| G6 | Use of a moved value (struct with `drop`), double move | C | neg `4725`, `move_use_after`, `2004`, `2005` |
| G7 | The address of a local leaves its frame (return, out pointer, struct field, via `as u64`) | C | neg `4721`, `4722`, `4723`, `1610`, `1611` |
| G8 | One `inout` place plus a second use of the same place in ONE call | C | neg `4724`, `inout_*_in_call` |
| G9 | A `&T` / `inout T` parameter cannot be copied or kept as a second name. A stored `&T` (field, result, type argument) is checked like a view (G28) and is read-only: no write through it and no method that changes its receiver | C | neg `4728`, `4729`, `7581`, `7582`, `ref_*` |
| G10 | `gc class` objects reachable from a root are never freed (no dangling `Gc[T]`); weak refs are cleared on collection | GC | `4700`, `520`, `500` |
| G11 | `v[a:b:s]` on a `Vec` builds a new `Vec` (copy): no view that can dangle or alias the source | by design | `4707` |
| G12 | `vec_free` zeroes ptr/len/cap: freeing the same variable twice is a no-op | by design | `4708` |
| G13 | Drop runs once per owned value, in reverse order, moved values are dropped by the new owner only | C + codegen | `2005` |
| G14 | `rt.heap_free` of a block that is already free (cached block): message `firn: double free (heap_free)`, exit 101, in every build level. Detection is a mark word at offset 8 (`p ^ FREE_MARK`) set when the block is cached and cleared when it is handed out again: one load and one store per call | P | `4730`, `4731`, `4734` (reuse stays clean), ub16, ub18 |
| G15 | Stack overflow by unbounded recursion: `firn: stack overflow`, exit 101. Linux x86-64 and aarch64: SIGSEGV handler on an alternate stack that only claims faults within 1 MiB of the faulting stack pointer, any other SIGSEGV stays 139; every `thread_start` child calls `sigaltstack` on a 32 KiB area above its own stack (`THREAD_ALT_BYTES` in `lib/gc/gc.fi`, `stackguard::THREAD_ALT` / `THREAD_ALT_A64`; firnc1 emits the same x86 text in `emit_spawn`). Windows x86-64: a vectored exception handler (`AddVectoredExceptionHandler`) claims `STATUS_STACK_OVERFLOW`, writes the message and ends with `TerminateProcess(-1, 101)`; the main thread and every other thread, also one created by a foreign library, get `SetThreadStackGuarantee(32 KiB)` from the TLS callback of the image (`stackguard::windows_tls_asm`). All levels including release-fast, with or without the thread runtime: every non-kernel, non-shared program installs the guard at start-up (one `mmap`, `sigaltstack`, `rt_sigaction`; on Windows two calls). firnc1 (x86-64 Linux) emits the same text (`stack_guard_start` in `lib/firnc1/codegen.fi`) | P | `4732`, `4862` (thread, all levels), ub05, ub26, `tools/safety/guard_targets.sh` (aarch64 under qemu, Windows under Wine, all three levels) |
| G16 | An explicit `x.drop()` on a local with a `drop` is a move: no second drop at scope end, reading `x` afterwards is rejected | C + codegen | `4711`, neg `4735` |
| G17 | `-MIN` (`-i32::MIN`, `-i64::MIN`, any signed width) | P (release-fast wraps to `MIN`) | `4810`, `4811`, ub13, ub14 |
| G18 | Shift count outside `0 .. bits-1` (also negative, also `<<=`) | P (release-fast: count modulo the width) | `4812`, `4813`, `4814`, ub15 |
| G19 | `MIN / -1`, `MIN % -1` | P (release-fast: `MIN`, `0`, no SIGFPE) | `4815`, `div_*_min_m1_i32` |
| G20 | `x += y`, `-=`, `*=`, `/=`, `%=`, `x++`, `x--` are exactly `x = x op y` (SPEC 12.7): overflow, underflow and `/ 0` panic (r935; before, they wrapped in every level) | P (release-fast wraps; `+%` / `-%` / `*%` spell the opt-in) | `4850`-`4855`, `4856`, `4857` |
| G21 | Dereference of a null raw pointer or a null `Gc[T]` (read or write, also a small offset such as a field): the same fault handler claims every fault with address `< 4096` and ends with `firn: null pointer dereference`, exit 101. A wild address (>= 4096) stays a plain fault (SIGSEGV 139 / Windows access violation). Linux x86-64 and aarch64 (`si_addr`), Windows x86-64 (`STATUS_ACCESS_VIOLATION`, faulting address `ExceptionInformation[1]`); all levels including release-fast, user programs, main thread and every thread that runs on an alternate stack. A fault from a non-canonical address also reports `si_addr 0` on x86-64, so it is reported with the same text | P | `4733`, `4736`, `4737`, `4738`, `4739` (wild stays 139), diff `safety_null_deref`, `safety_null_write`, ub01-ub04, ub28 (wild), `tools/safety/guard_targets.sh` |
| G22 | `x / 0`, `x % 0`, `x /= 0`, `x %= 0` with an integer type and a literal (or `const`) zero divisor: `division by the constant 0` / `remainder by the constant 0`. Holds in EVERY build level, also release-fast, where a variable zero divisor is a SIGFPE. Literal shift counts: G30 | C | neg `4740`, `4741`, `4744`, ok `4745`, diff `neg_safety_*` |
| G23 | `a + b`, `a - b`, `a * b` (also nested, with unary minus and `const` operands) whose operands are all literals or `const` integers and whose exact result does not fit the integer type: `constant overflow: the result does not fit into the type T`. Holds in EVERY build level, also release-fast, where it would wrap. Types i8-i64, u8-u64 and usize, `+%` / `-%` / `*%` are not checked | C | neg `4746`, diff `neg_safety_const_overflow_*`, ok `safety_const_overflow_ok` |
| G24 | `return`, `break`, `continue` that leaves a `defer` / `errdefer` body: firnc0 and firnc1 both reject it (firnc1 used to crash with SIGSEGV, r1436) | C | neg `defer_return`, `defer_break`, diff `neg_safety_defer_*`, ok `safety_defer_loop_ok` |
| G25 | `g as u64` / `g as i64` / any integer type with `g: Gc[T]`: `conversion from Gc[T] to u64 is not allowed: an integer is not a collector root, cast to a raw pointer first ('as *mut u8') to hold the address on purpose`. Both compilers, every build level. The explicit two-step cast stays legal (it is the runtime's own way to hold an address) and is the remaining hole of N13 | C | neg `4747`, diff `neg_safety_gc_int_cast`, ub27 |
| G26 | `rt.Buf` and every struct / array holding one is move-only (O1 extended): `var b = a`, `f(a)`, `return a` or a struct literal field moves it, the later use is `use of moved value 'a'`. A deliberate bit copy is `rt.buf_bits_copy(&target, &source)`, `rt.buf_take(&b)` leaves an empty `Buf` behind, `rt.buf_swap`. Calling a function-pointer field of such a struct only reads the receiver. firnc0 and firnc1 print the same message at the same line:column | C | `tools/safety/moves/bad_buf_copy.fi`, `bad_struct_holding_buf.fi`, `ok_buf_flow.fi` |
| G27 | A method with `*mut self` / `inout self` needs a receiver that may be written: `c.bump()` with `let c`, a by-value parameter `c`, a loop or `match` binding (also `c.part.bump()`, `c.items[i].bump()`) is `'C.bump' changes its receiver, but 'c' is bound with 'let' and cannot be modified`. The name of a `with` block is writable, closing it changes it. A receiver behind a pointer or an `inout` parameter is not affected; `&c` passed by hand to a `*mut` parameter is not checked (r1665) | C | neg `7072`, `7073`, ok `7074` |
| G28 | A view or reference keeps its owner through any value: struct field, tuple, enum payload, `Vec` element, closure, result of a function or method (a summary computed from the body says which parameter the result looks into), argument stored behind a parameter. After the owner was freed, moved, could grow or left its scope, using the value is an error; so is growing a `Vec` while a `for` walks it. For callees without a body (`extern fn`, `dyn`, function values) the result looks into every reference and view argument. Raw pointers and addresses in integers that are stored through a pointer, returned as an integer or kept in an integer `static` are not followed (`unsafe` answers for them), The fields of a `gc` object are followed through nested objects and through every handle the function knows of it (chains are cut after 8 names, the prefix then stands for the rest). An element counts: freeing or growing "some element" of a container ends what looks into any of them, containers in containers are followed, a `defer` also ends what a `return` gives out, and writing over a value with a `drop` ends what looks into the old one. A generic instance holds what its type arguments can hold, and inside a function on such a container a pointer made of a number points into its storage, so `Map`, `Set`, `Deque`, `Channel`, `Arc` and user-written generic containers keep what their elements look into | C (B5) | `tools/safety/borrow/view_*`, `ok_views_*`, `tools/safety/borrow_fuzz`, `tests/7580`, `tools/langprobe/safety.probe` |
| G29 | A raw pointer (bare, in a struct of the program, behind a library container such as `Vec[*T]`, or captured by a thread closure) reaches a thread only from inside `unsafe`: `'T' holds a raw pointer and reaches another thread: hand it over inside 'unsafe'`. Also through helpers of the program; a helper that hands over inside `unsafe` has taken it on. Not reported: library helpers (they answer for their own pointers), the buffer of `chan_send` (its bytes are copied), a `&T` captured in a scoped thread. Part of `--send-check=on` | C | `tools/safety/send/*raw*` |
| G30 | A shift by a literal or `const` count outside `0 .. bits-1` (also `<<=`), in every build level | C | neg `7794`, `7795` |
| G31 | A method that changes its receiver cannot be called on anything reached through a `&T` parameter (`a.v.push(1)`, `a.bump()`); a `&T` is not accepted where a plain `*T` / `*mut T` parameter is expected, and neither is `inout` (both compilers since 31.12.2026) | C | neg `7798`, `7799`, `ref_closure_to_raw_param`, ok `7800` |
| G32 | A `requires` / `ensures` that was not proven is checked at run time (both compilers; only firnc0 proves, docs/CONTRACTS.md) | C or P | `7823`-`7838`, neg `7840`-`7843`, `tools/contracts/run.sh` |

## Non-guarantees (nothing catches these)

Green tests that PIN the current behaviour: `4709`-`4712`. Everything else is in `tools/safety/ub/` and recorded
(a result may change with the allocator; the table is a snapshot, not a promise).

| # | Case | Outcome today (all safe levels) | Proof |
|---|---|---|---|
| N1 | (closed by G21, 08.11.2026) | | ub01, ub02 |
| N2 | (closed by G21, 08.11.2026) | | ub03, ub04 |
| N3 | (closed 23.12.2026: the image has a TLS directory whose callback gives EVERY thread its stack reserve, also one that a foreign library created; G15) | | `tools/safety/windows/`, `guard_targets.sh` |
| N4 | Raw pointer arithmetic past an object | needs `unsafe` (error by default); inside it reads / writes whatever is there | ub22 |
| N5 | `rt.heap_free` twice, when the first free already gave the block back to the kernel (more than 16 pages, or the size cache was full) | accepted (a second `munmap`); a later access faults. A free of a CACHED block is caught, see G14. A free of a block that was handed out again in between is a free of a live block and not detectable. Opt-in: after `rt.heap_debug_enable()` every free is caught while its address is among the last 4096 frees (`4863`) | ub16 |
| N6 | Read after `rt.heap_free` | returns 0 today for small blocks (wiped and cached); T for blocks that were `munmap`ed. Opt-in debug heap: always T (`4864`) | ub17 |
| N7 | Copy of a `Vec` or an `rt.Buf` (`var w = v`): since 20.11.2026 (`Vec`) and 29.11.2026 (`Buf`) a move (O1, default; `--moves=off` restores the old copy). The later use of `v` is a compile error, so the double free through a copy cannot be written; a deliberate bit copy goes through `bits_copy` / `vec_take` / `vec_push_bits` (`std.vec`) and `rt.buf_bits_copy` / `rt.buf_take` / `rt.buf_swap` | C (default); P on the second free with `--moves=off` | ub18 (built with `--moves=off`; default: CERR), `4731` (bit copy), `tools/safety/moves/` (`bad_buf_copy`, `bad_struct_holding_buf`, `ok_buf_flow`) |
| N8 | A view into an `rt.Buf` or a `Vec` used after its owner was freed, grown or moved: **closed by B5 and G28**, also through helpers, fields, containers and the fields of a `gc` object. Still open: a view hidden in an integer or in raw memory (only reachable through `unsafe`), and two handles of one object that a function only receives from its caller (two parameters, elements of a container parameter) | C (B5); the open rest is dangling. Opt-in debug heap: T (`4865`) | ub19, ub20 (CERR), `tests/neg/7061`, `7062`, `7065`, `7066`, `tools/safety/borrow/view_*` |
| N9 | Pointer to a `Vec` element, or a slice `v[a..b]`, after the `Vec` grew, was freed or moved: **closed by B5 and G28**, same limits as N8 | C (B5); the open rest is dangling. Opt-in debug heap: T (`4866`) | ub21 (CERR), `tests/neg/7063`, `7064` |
| N10 | Two raw pointers to one local (still accepted). Raw pointer plus `inout` of the same place in DIFFERENT statements: C by default (O3, rule B1; `--borrow=off` opts out) | accepted, defined by execution order | ub23 (CERR), green pin `4709`, `tools/safety/borrow/bad_alias_after_inout.fi`, `bad_alias_in_loop.fi` |
| N11 | `Vec[T]`, `rt.Buf` and every struct / array holding one is move-only since 20.11.2026 (`Buf`: 29.11.2026) (O1, default; `--moves=off` restores the trivial copy). Slices `v[a:b]`, `v.copy()`, `v[a:b] = w` only read their operands | C (default) | `tools/safety/moves/`, `tests/neg/4712_safety_vec_use_after_move.fi` (closed for `Vec` and `Buf`; `Gc[T]` and plain structs stay trivial by design) |
| N13 | A `Gc[T]` hidden as integer or stored in raw memory is NOT a root. Turning it into a raw pointer needs `unsafe` (reported like N16: warning by default, error under `--unsafe=error`; neg `7801`), `g as u64` is rejected (G25). What the program does inside `unsafe` is not followed | object is collected while the raw copy still holds the address | ub24, ub27 (CERR) |
| N14 | (closed by G17, r903) | | |
| N15 | (closed by G18, r914) | | |
| N16 | `unsafe { }` | ENFORCED for the program's own files. `unsafe { }` and `unsafe fn` (also in `impl`) are checked by firnc0 and firnc1 with the same texts and positions: raw pointer deref, casts, arithmetic, indexing, asm, calls of an `unsafe fn` and lending a raw pointer to a reference parameter or receiver are errors without `--unsafe=`. `lib/` has 0 open sites (`unsafe_ratchet.sh`). Open: libraries and packages are not checked by default; most marks are mechanical and wrap whole bodies; `transmute`, MMIO and `Gc[T]` internals are not sites. |
| N17 | Data races between threads. Rejected: collector objects and non-atomic counters (O2), raw pointers without `unsafe` (G29). `--race` (warning by default) reports a `static mut` of the program that two threads reach without a lock, also writes to the memory behind the pointer or address it holds (`*(S as *mut u64) += 1`, neg `7797`). Still open: two threads writing through pointers that were handed over inside `unsafe`, pointers kept in locals, fields or closures, a lock that is only tried, and no `Sync` trait | undefined | |
| N18 | Exclusivity of `inout` across statements and through callees. Checked by default since 20.11.2026 (`--borrow=off` opts out; SPEC 1560, ROADMAP r193). `--borrow=on` (O3) rejects a raw pointer used after `inout` of its place (B1), `f(inout a, p)` with `p = &a` (B2) and a raw pointer into the target of a reference parameter (B3), also through struct fields, function results, the receiver and arguments of methods and closure bodies | C by default for B1-B3; accepted with `--borrow=off` | ub23, `tools/safety/borrow/` |
| N19 | Lifetime analysis is not a proof: "where the analysis cannot decide, it allows" (SPEC 3.6.1). Closed: E1 (a closure value carries the addresses it captured), E2 (integer parameters), E3 (`extern fn`, B4). Still open: E4, a call through a function value has no summary, so a callee that stores a view or the address of a local through a raw pointer (in its own `unsafe`) is not seen | escapes through unknown callee chains can pass | docs/ROUND79.md, `tools/escape/`, `tools/safety/borrow/bad_local_to_extern.fi` |

## Opt-in checks and checks that became default

| # | Flag | Rule | Proof |
|---|---|---|---|
| O1 | `--moves=vec` (default since 20.11.2026, `--moves=off` opts out) | `Vec[T]`, `rt.Buf` and every struct / array holding one is move-only: `let w = v`, `f(v)`, `return v`, a struct literal field move the value; the later use is `use of moved value 'v'`; also `moved inside a loop`, `moved in only one branch`, `cannot move a field out of its owner`. Same checker as for types with a `drop` (`moves.rs` / `moves.fi`), no drop calls are generated. firnc0 and firnc1 print the same message at the same line:column | `tools/safety/moves.sh` (9 cases, firnc0 and firnc1 with `FIRNC1`), ub18 with the flag |
| O2 | `--send-check=on` (default since 20.11.2026, `--send-check=off` opts out) | `'Gc[T]' cannot be sent to another thread: a collector object could be changed by two threads at once`, `'RefCount[T]' cannot be sent to another thread: its reference counter is not atomic, use an 'Arc'`. The sinks are `thread_start`, `jobs.spawn` / `parallel_for` / `parallel_each` / `group_go`, `pool.submit` / `run_all`, `chan.chan_send` / `chan_send1` / `chan_try_send`; a function that passes its own parameter on to a sink is a sink itself, so a new helper needs no entry. Casts to `*mut u8` / `u64` are looked through. `compiler/src/sendcheck.rs`, twin `lib/firnc1/sendcheck.fi` | `tools/safety/send.sh` (firnc0, with `FIRNC1=<binary>` also firnc1) |

| O3 | `--borrow=strict` (B1-B5, default since 23.12.2026 in both compilers), `--borrow=on` (without B4), `--borrow=off` | B1 `the raw pointer 'p' is used after 'a' was passed as 'inout'` (loops are scanned twice, branches are merged, a branch that leaves the function does not count); B2 `the raw pointer 'p' points into 'a', which is also passed as 'inout' in this call`; B3 `a raw pointer into the target of the reference parameter 'c' cannot be created` (`&c.f`, `&c[i]`, `&*c` unless passed directly to a reference parameter); B4 `the address of the local 'x' escapes into 'f', whose body is not known here` (`extern fn`; the way out is `#[allow_escape]` on the `extern fn` that only reads during the call, or on the calling function); B5 `the view 's' is used after 'b' was freed` / `could grow` / `was moved` (`rt.buf_str(&b)`, `v[a..b]`, `&v[i]`; which calls invalidate is computed from the callee's body, only `buf_grow`, `buf_free`, `vec_grow` and `vec_free` are listed). Comparing a stale address and reading `.len` of a stale view stay legal. `compiler/src/borrowcheck/`, B4 in `escape.rs`; firnc1: `lib/firnc1/borrow*.fi`, `fncalls.fi`, B4 in `escape.fi` | `tools/safety/borrow.sh` (15 cases, with `FIRNC1=<binary>` also firnc1), `tests/7060`, `tests/neg/7061`-`7066` |

Why `--send-check=on` and `--borrow=on` became the default (measured 20.11.2026, `tools/safety/safety_audit.sh`, `STEP=1`: `examples/`, `bench/`, `tools/*/`, `bin/`, every program of `tests/`, `tests/stable`, `tests/opt`, `tests/diff`, 3143 programs, all imported `lib/` modules):
- `rt.Buf` became move-only (29.11.2026, same switch): `tools/safety/moves_audit.sh` found 67 messages in 268 of 2107 programs (50 in `lib/`); all sites migrated (explicit bit copy `rt.buf_bits_copy` / `rt.buf_take` / `rt.buf_swap` / `bits_copy` / `bits_swap`, `size_of[T]()` instead of `[x; 2]` size tricks, a restructured `compress.auto` open path). Calling a function-pointer field (`(*c).hook(..)`) of a struct holding a `Vec` / `Buf` no longer counts as a move of the receiver (it was a false positive in both compilers). Frozen goldens `1280`, `1285` use `io.fmt_len(f)` and then `f`: they build with `--moves=off`.
- `--moves=vec` became the default (r1543): all 19 library sites in 10 files were fixed, 0 messages remain over the corpus except the intended negative cases. Frozen goldens `4241`, `4712`, `4731` build with `--moves=off` (`tools/stability/moves_off.txt`).
- `--send-check=on`: **0 findings** over the 3143 programs and in `lib/`; the table covers 10 thread entry points and pointees of raw pointers. firnc1 has the same check and the same default. Opt out: `--send-check=off`.
- `--borrow=strict` (B1-B5, 23.12.2026): `safety_audit.sh` reports 0 findings over 6070 programs for x86-64 Linux (one probe per library module included) and over the 2625 module probes for Windows and Android. On the way it found one address that was held across a possible growth (`snap_merge` in `lib/firnc1/escape.fi`, now taken again in every round). B5 had 2 kinds of false alarm: `"a" + view` (a join is a copy, the rule knows that now) and `free; try r` after `failed(r)` in `lib/db` (now `return r`, or one cleanup path in front of the `try`). B4 hit every program that talks to a foreign system library: the Windows seam and the Windows, Android, macOS and GLES back ends hand local addresses to functions that only use them during the call; 121 declarations carry `#[allow_escape]` now. A new `extern fn` of that kind needs the attribute too, `borrow.sh` probes the back ends. The audit takes `TARGET=` and probes every library module, because no Linux run can see those. It lists programs that stop at another error separately (negative tests, and parts of `lib/str`, `lib/num`, `lib/gc` that only compile through their facade). firnc1 has the same levels, default and texts. Cost of all checks of 23.12.2026 together (callgrind instructions): firnc0 +0.06 % on `examples/tour.fi` and +0.51 % on `bin/firnc1.fi` (dev-fast, `--emit=asm`), firnc1 +1.71 % on `examples/tour.fi`, a third of it because firnc1 hashes its own, larger binary for the cache key.

## Tools that watch the front-end and the unchecked corners (08.11.2026)

- `python3 -I tools/safety/fuzz_frontend.py --runs N --seed S [--keep DIR]`: mutates `tests/*.fi` (byte cut, line copy / swap, token insert, truncation) and compiles every mutant with firnc0 (`--emit=asm`) and firnc1. A signal, a timeout or a Rust `panicked at` is a **crash** (exit 1). Different accept / reject between the two compilers is counted as `disagree` (not a failure, only listed). `test.sh` section 149 runs 80 mutants.
- Measured 12.11.2026 (seed 2, 1200 mutants, firnc0 and firnc1 both built from main `abe6d3aef`): 0 crashes, 0 accept / reject disagreements. The 3 disagreements of 08.11. came from a stale `.firnc1` (built before G22): always rebuild it (`bin/firnc1.fi`) before fuzzing.
- `bash tools/safety/unsafe_audit.sh [dir ...]`: exact count of unsafe sites per file from the type checker (`--unsafe=warn`). `bash tools/safety/unsafe/run.sh`: mode tests and the migrated-module check.
- `bash tools/safety/rawptr_audit.sh`: counts raw pointer casts and `(*p)` sites per `lib/*` directory. An approximate size of the N16 job (`unsafe { }` has to mark all of it first), not a proof.

## Segment rights (r898)

| Target | Artefact | Result |
|---|---|---|
| Linux x86-64 user ELF | `examples/tour.fi` (`readelf -lW`) | `R` / `R E` / `R` / `RW`, `GNU_STACK` RW. **No RWX** |
| Linux x86-64 user ELF, tiny | `examples/hello.fi`, release-safe | one `R E` segment (no data), `GNU_STACK` RW |
| Linux aarch64 ELF | `examples/tour.fi` | `R E` (text + rodata) / `RW`, `GNU_STACK` RW. **No RWX**; rodata is executable (page granularity) |
| Windows PE x86-64 | `fib`, `hello`, `tour` with `--target=x86_64-windows` | sections: `.text` RX, `.rodata` **R** (r902: `.section .rodata,"dr"` for the PE target; before it was RW 0xC0000040), `.data` RW, `.bss` RW, `.idata` RW, `.reloc` R. **No W+X section**. `DllCharacteristics 0x160` = NX_COMPAT + ASLR + HIGH_ENTROPY_VA |
| Osum user programs | `kernel/user/user.ld` (PHDRS) and `/root/vw/wg/ls.elf` | `R E` / `R` / `RW`: split correctly |
| **Osum kernel** | `osum.mb` built 08.09., 14.10., 18.10.2026 and `/k0.mb.elf` | **RWE**: LOAD 2 (`.utext .rodata .data .bss`) is `RWE`, LOAD 1 (`.text`) `R E`, `GNU_STACK` **RWE** |

**Kernel RWE: not changed here, reason.**
- Cause: `kernel/kernel.ld` has no `PHDRS`; the executable `.utext` (ring-3 pages, 2 MiB aligned) sits in the same segment as `.rodata/.data/.bss`, and `ld -n` is used. `tools/build-kernel.sh` filters the linker warning `LOAD segment with RWX` on purpose.
- Fixing the ELF flags alone changes nothing at run time: the multiboot loader and `boot.s` build their own identity-mapped page tables and ignore the segment flags; only stack pages carry NX (round K1). A real fix is W^X in the kernel page tables (`.text` RX, `.rodata` R+NX, `.data/.bss` RW+NX, `.utext` user+RX) plus `PHDRS` and `-z noexecstack`.
- That touches the Osum boot path and needs the QEMU gates of the Osum repo (other workers are active there), so it is a roadmap item, not a drive-by edit.

## Gaps (roadmap)

- Kernel W^X (page tables + PHDRS + `noexecstack`).
- Use after `heap_free` (reads of cached blocks return 0, no detection) and double free of uncached blocks (N5, N6).
- Add `unsafe { }` and enforce it for raw pointer dereference (N16); the whole library has to be marked first (`rawptr_audit.sh` measures the size).
- Roots for `Gc[T]` stored in raw memory or behind `as *mut u8 as u64`: documented only (N13).
- Debug heap (`rt.heap_debug_enable()`) is opt-in and x86-64 Linux; making the checks the default for N5/N6/N8/N9 costs one `mmap` per free and 1 page per block, so it stays a switch.

## Open items (review 31.12.2026)

What can still be closed needs a language or product decision; the rest is a limit of `unsafe` or of a
lifetime analysis without annotations.

| items | what closing needs | cost | kind |
|---|---|---|---|
| N4, N16, inside `unsafe` of N8/N9 | nothing: `unsafe` is where the program answers for itself | - | limit |
| N5, N6 | the debug heap as default (quarantine + `mprotect`) | one `mmap` per free, a page per block | decision |
| N10 | forbid two raw pointers to one local | breaks ordinary pointer code, order of execution is defined | limit |
| N13 | typed roots for `Gc[T]` kept in raw memory or as an address | new runtime mechanism and annotation | decision |
| N17 | a `Sync` counterpart for memory two threads write | marker on types and on `static mut` | decision |
| N8 handles from the caller | know which parameters may hold the same collector object | false alarms between unrelated objects | limit |
| N19 E4 | a summary for calls through function values | false alarms on callbacks, or a mark on function types | decision |
