# tools/fui/icons_local

Fluent-style glyphs that Fluent System Icons does not ship, drawn on the 24 grid
with the regular 1.5 stroke so they match the generated set.

- Files: `<name>_<size>_<style>.svg` (only `<path d>` fills are read); a missing
  size/style falls back to the nearest grade at draw time.
- Registered in `ICONS` of `tools/fui/ds_icons.py` with folder `LOCAL`.
- Add to the catalogue without refetching Fluent: `python3 -I tools/fui/ds_icons.py --add lib/fui <cache dir>`.
- Tests: `tools/fui/ds_icons_main.fi` (golden sheets `tools/fui/golden_icons`),
  `tools/fui/ds_symbol_main.fi` (`battery_plug` = `ds_symbol.BATTERY` + `PLUGGED`).
- `loader_*`: mod loader marks of the launcher, copied from the JARVIS web app (24 px only).
