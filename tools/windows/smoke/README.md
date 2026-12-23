# Windows smoke test

Checks an installed toolchain on a real Windows machine: project commands,
a path dependency and a fixed list of thread, process and file programs.

- Build the kit: `tools/windows/smoke/kit.sh smoke.zip`
- On the machine: unpack, then
  `powershell -ExecutionPolicy Bypass -File smoke.ps1 [-Firn <path to firn.exe>]`
- Exit code 0 means every line says PASS. The scratch folder is removed.
- `programs.txt` is the program list; add a test there, not in the script.
