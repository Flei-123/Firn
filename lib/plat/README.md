# lib/plat

The platform layer under fUi: what differs between Linux, Android, Windows and
the browser. Callers: lib/fui and the fUi programs. The variants of a module
live in `lib/@android`, `lib/@web` and `lib/@windows` under the same name.

- `fontfile.fi` — the one way an installed font file becomes a font set
  (mapped, not copied). Gate: `tools/fui/ram_gate.sh`.
- `fontpick.fi`, `sysfont.fi`, `uifont.fi`, `uifallback.fi` — which font files
  a program uses.
- `assetio.fi` — bundled assets.

Tests: the programs in `tools/fui` (`tools/fui/run.sh`).
