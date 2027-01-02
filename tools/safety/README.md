# tools/safety

Proofs for `docs/SAFETY.md`. `test.sh` section 149 runs `run.sh`, `pe.sh`, `moves.sh`, `send.sh`, `borrow.sh`,
`unsafe/run.sh`, `unsafe_ratchet.sh` and `fuzz_frontend.py`.

- `run.sh`: builds every probe in `ub/` per build level and compares with `expected.txt` (`--update` rewrites it).
- `moves.sh`, `send.sh`, `borrow.sh`: reject and accept cases per rule. The first line of a case names the expected
  message or exit code. `FIRNC1=<binary>` checks firnc1 with the same cases.
- `unsafe/run.sh`: `--unsafe` diagnostics; with `FIRNC1` also the firnc0/firnc1 twin check.
- `unsafe_ratchet.sh`: no `lib/` directory may gain sites outside `unsafe` (`unsafe_baseline.txt`, `--update` rewrites
  it). `--changed` is the merge check (`unsafe_sites` in `tools/gate/checks.list`): it compiles only the directories
  with changes (`changed_dirs.sh`) and reports those of `unsafe_open.txt` without failing; a site that appears in an
  unchanged directory is left to the full run. It counts what an x86_64-linux build type-checks: the `lib/@<platform>/` variants without a symlink,
  `//#include` fragments and never-instantiated generics are not measured.
- `unsafe_mark.py`: adds `unsafe` to a module; `unsafe_narrow.py` is its one-statement form. Name a symlinked module
  by the path it loads under (`lib/std/map.fi`, not `lib/rt/map.fi`); the link stays a link.
- `unsafe_mark_programs.py`: the same for every program under `tests/` and `examples/` (not the frozen
  `tests/stable`): it collects the sites of all programs, marks them and reverts to whole bodies or gives a file up
  when a program no longer compiles as before. Generated programs are only reported, never edited: mark their sources
  (`tools/strlib/src`, `lib/rc/parts`) and regenerate; `tools/hygiene/check.sh` fails on a hand-edited copy.
- `guard_targets.sh`: stack and null guards on aarch64 (qemu) and Windows (Wine); `windows/` holds its Windows-only cases.
- `safety_audit.sh`: findings over the whole tree, before a rule becomes a default. `TARGET=` and `SCOPE=modules`
  reach the modules of another platform, which no Linux run sees.
- `moves_audit.sh`, `unsafe_audit.sh`, `rawptr_audit.sh`: counts for a migration, no gates.
