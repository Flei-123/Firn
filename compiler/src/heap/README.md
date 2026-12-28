# heap: the allocator of the compiler

The compiler makes millions of small blocks on short-lived threads and frees many of them on another thread. In glibc
every such free takes the lock of a foreign arena: a one-line build switched threads 15,000 times. This pool has no
owner: a freed block goes to the thread that frees it.

| File | Task |
|---|---|
| `pool.rs` | the `GlobalAlloc`: up to 32 KB from the pool, the rest from the system |
| `cache.rs` | the free blocks of one thread; nearly every call ends here, without a lock |
| `shared.rs` | per size a stack of batches that threads hand to each other |
| `region.rs` | fresh memory: 32 MB of address space at a time, on huge pages |
| `classes.rs` | the 40 block sizes |
| `glibc.rs` | `mallopt`, `malloc_trim`, `madvise` for what the pool does not hold |
| `counting.rs` | live and peak bytes for `--timings`; the `#[global_allocator]` in `main.rs` |

Only on Linux with glibc; elsewhere every block comes from the system. Small blocks are never given back to the system:
the process ends within seconds. Measured with `examples/fui/notes.fi` (26.12.2026 base, 64 cores, busy): CPU time of a
one-line build 4.6 -> 2.9 s, peak memory 213 -> 265 MB, of a cold build 398 -> 496 MB.

Tests: `cargo test heap::` (blocks across threads, growing, zeroed blocks, size classes).
