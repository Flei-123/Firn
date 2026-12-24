# tools/toctou

Proves that the compiler invents no second load of attacker-writable memory.
Entry point: `check.sh` (test.sh stage 140); `check.py` reads the listings of
`toctou.fi`. Background: `docs/SECURITY-TOCTOU.md`.
