# borrow_fuzz: random ownership programs

Generates programs without `unsafe` (moves, views, `&T` / `inout`, buffer growth,
closures, helper returns, `defer`), compiles them and runs every accepted one on
the poisoning heap (`rt.heap_debug_enable`): a freed block faults on access.
A program the compiler accepts must exit 0.

```
python3 -B tools/safety/borrow_fuzz/run.py --firnc compiler/target/release/firnc \
    [--firnc1 /path/to/firnc1] --lib lib --count 10000 --out /tmp/findings
```

- `--emit N` prints the program of seed N.
- `--flags=--borrow=off` is the counter-check: it must report crashes.
- `reduce.py --firnc .. --lib lib findings/crash_*.fi` shrinks a finding.
- A finding becomes a negative test in `tools/safety/borrow/`.

Files: `gen.py` (entry), `owners.py`, `views.py`, `blocks.py` (statements),
`model.py` (which views are stale), `prelude.py` (Firn helpers), `run.py`.

Not generated yet: `Map`, `Set`, `Arc` (their elements are not tracked, see the roadmap).

Gate: `tools/safety/borrow.sh` runs a short fixed-seed round.
