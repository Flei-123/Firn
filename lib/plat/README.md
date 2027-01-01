# lib/plat

The platform layer under fUi: what differs between Linux, Android, Windows and
the browser. Callers: lib/fui and the fUi programs. The variants of a module
live in `lib/@android`, `lib/@web` and `lib/@windows` under the same name.

- `fontfile.fi` — the one way an installed font file becomes a font set
  (system fonts mapped on Linux, Android and Windows; fonts elsewhere
  are copied). Gates: `tools/fui/ram_gate.sh`, `tools/fui/fontfile_gate.sh`.
- `fontpick.fi`, `sysfont.fi`, `uifont.fi`, `uifallback.fi` — which font files
  a program uses.
- `assetio.fi` — bundled assets.

Tests: the programs in `tools/fui` (`tools/fui/run.sh`).

`envblob` (environment block; Android adds launch parameters) and `touchdev` (is the screen the input device) have Android twins in `lib/@android/plat/`.
