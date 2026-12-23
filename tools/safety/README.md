# tools/safety

Proofs for `docs/SAFETY.md`. `test.sh` section 149 runs `run.sh`, `pe.sh`, `moves.sh`, `send.sh`, `borrow.sh`,
`unsafe/run.sh` and `fuzz_frontend.py`.

- `run.sh`: builds every probe in `ub/` per build level and compares with `expected.txt` (`--update` rewrites it).
- `moves.sh`, `send.sh`, `borrow.sh`: reject and accept cases per rule. The first line of a case names the expected
  message or exit code. `FIRNC1=<binary>` checks firnc1 with the same cases.
- `guard_targets.sh`: stack and null guards on aarch64 (qemu) and Windows (Wine); `windows/` holds its Windows-only cases.
- `safety_audit.sh`: findings over the whole tree, before a rule becomes a default. `TARGET=` and `SCOPE=modules`
  reach the modules of another platform, which no Linux run sees.
- `moves_audit.sh`, `unsafe_audit.sh`, `rawptr_audit.sh`: counts for a migration, no gates.
