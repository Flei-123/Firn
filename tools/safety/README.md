# tools/safety

Gates and helpers for the memory-safety rules (docs/SAFETY.md).

| Script | Purpose |
|---|---|
| `run.sh`, `pe.sh` | UB probes per build level against `expected.txt` |
| `borrow.sh`, `moves.sh`, `send.sh` | borrow, move and thread-send rules |
| `unsafe/run.sh` | `--unsafe` diagnostics, default mode, twin check (with `FIRNC1`) |
| `unsafe_ratchet.sh` | no `lib/` directory may gain sites outside `unsafe` (`unsafe_baseline.txt`) |
| `unsafe_audit.sh` | counts those sites per file or per directory |
| `unsafe_mark.py` | adds `unsafe` to a module; `unsafe_narrow.py` is its one-statement form |
| `*_audit.sh`, `fuzz_frontend.py` | measurements and front-end fuzzing |

Callers: `test.sh` stage 149.

The ratchet counts what an x86_64-linux build type-checks: the `lib/@<platform>/`
folders, `//#include` fragments and never-instantiated generics are not measured.
