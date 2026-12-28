# lib/fui/shaping

Glyph selection for runs that are not syllabic (mirroring, Arabic shapes, GSUB). Internal to `fui.runshape`, the
only way to shape text: nothing else imports these modules, apart from `tools/fui/gsubctx_main.fi`, which proves
the single GSUB steps. Gate: `bash tools/shaping/run.sh`.

| module | what it does |
|---|---|
| select | the glyph of every position of a run |
| arabicforms | Arabic shapes, and presentation forms for fonts without GSUB |
| gsubapply | GSUB lookups over the positions and their extra glyphs |
| words | access to the work arrays |
