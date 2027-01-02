# tools/stack_e

Graphics stack E requirements: `run.sh` is the gate (test.sh), `run_g*.sh` are its parts.

- `run_g5.sh` `--shared`: Windows DLL (Wine) and Linux/aarch64 `.so`, with the C hosts `host_*.c` and the libraries `lib_*.fi`.
- `winkit.sh` the Windows DLL tiers of G5 as a ZIP for a real PC (`winkit_run.py` runs there);
  started by `tools/windows/realpc.sh dll`.
