# tools/release/windows

Everything that is specific to the Windows release archive (`windows-x86_64`).

- `assemble.sh TOP FIRNC CACHE`: called by `tools/release/publish.sh`; adds `firnfmt.exe`, licenses, the VS Code extension, the installer to the archive tree.
- `install.ps1` / `INSTALL.cmd`: installer. Inside the archive it runs `bin\firn.exe install` against the channel; as a stand-alone script (`irm <channel>/install.ps1 | iex`) it downloads and verifies the archive first.

Tests: `tools/toolchain/run.sh`. Docs: `docs/TOOLCHAIN.md`, `docs/IDE.md`.
