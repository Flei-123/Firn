# font.cssmatch

CSS font selection (family list, generic keywords, aliases, style, weight, per-character fallback) over a
face set that stays with the caller.

- Entry points: `csspick.pick_face`, `fallback_face`, `color_face`.
- Hooks (`cssreq.Source`): read one face, ask for a glyph, rank the weight of an installed face.
- No shared state: matching from several threads is safe while the face set is not changed.
- Caller: Certus `lib/font/metrics.fi` (which also keeps the pick caches, `@font-face`, variable instances
  and system font loading).
- Not handled here: `font-stretch` and `unicode-range` (the caller decides which faces enter the set).
- Test: `tools/fui/cssmatch_main.fi` (run by `tools/fui/run.sh`).
