# lib/toolchain

The `firn` driver, one source for Linux and Windows. Entry point:
`tools/toolchain/firn_main.fi` (built as `firn` / `firn.exe`; argv0 `firnc`
makes it a proxy to the chosen compiler). `tccmd.fi` dispatches the commands.

- Projects: `tcbuild.fi` (run, build, check, test, fmt, eval), `tcnew.fi` (new),
  `tctools.fi` (which compiler, library, formatter and templates to use).
- Dependencies and the package index: `pkg/` (its own README).
- Installation: `tcinstall.fi`, `tcupgrade.fi`, `tcfetch.fi`, `tcmanifest.fi`,
  `tcprune.fi`, `tcshim.fi`, `tcdoctor.fi`, `tcuninstall.fi` (+ `tcshellrc.fi`: takes back the installer's PATH lines).
- Platform differences live only in `tcplat.fi` / `tcplat.windows.fi`.

Tests: `tools/toolchain/run.sh`, `tools/firn/test_firn.sh`, `tools/windows/smoke/`.
