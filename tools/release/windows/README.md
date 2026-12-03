# tools/release/windows

Everything that is specific to the Windows release archive (`windows-x86_64`).

- `assemble.sh TOP FIRNC CACHE`: called by `tools/release/publish.sh`; adds `firnfmt.exe`, the MinGW binutils bundle (cached in CACHE), licenses, the VS Code extension, `firn.cmd/ps1` and the installer to the archive tree.
- `fetch_binutils.sh OUT`: downloads `as.exe`, `ld.exe` and their DLLs from the MSYS2 mirror.
- `install.ps1` / `INSTALL.cmd`: installer. Inside the archive it runs `bin\firn.exe install` against the channel; as a stand-alone script (`irm <channel>/install.ps1 | iex`) it downloads and verifies the archive first.
- `firn.cmd` / `firn.ps1`: project commands (`new`, `run`, `check`, `test`, `fmt`) for the VS Code extension; `firn update` and the other toolchain commands are `firn.exe`.

Tests: `tools/toolchain/run.sh`. Docs: `docs/TOOLCHAIN.md`, `docs/IDE.md`.
