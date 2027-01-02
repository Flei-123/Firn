# tools/windows

Gates for the `x86_64-windows` target (under Wine) and the runner for real Windows PCs.

- `run.sh` cross check Linux/Windows over `tests/`; `machine.sh` checks the PE file itself,
  `coff.sh` the `-c` objects written without `as`.
- `realpc.sh [kit...]` builds the test kits (`threadkit.sh`, `../{async,db,appkit,desktop,stack_e}/winkit.sh`)
  and runs them on a free Windows PC via `heavy --anywhere`; `realpc_run.cmd` is its half on the PC.
- The other `*.sh` are single-topic gates; each names its topic in its header.
