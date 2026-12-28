# lib/fui/syllabic

Shaper of the scripts that are built from syllables: the Indic blocks U+0900-0DFF (Sinhala included), Khmer and
Myanmar. Entry: `syllabic.fi` (`syllabic_bind`, `syllabic_shape`), called by `fui.runshape`, which positions the
glyphs with `place.fi`.

- `chars.fi` character categories and split vowels
- `indic.fi`, `khmer.fi`, `myanmar.fi` syllable borders, reordering, feature order; `reorder.fi` the Indic glyph moves
- `lookups.fi` GSUB stages applied to one syllable (`glyphs.fi`)
- `engine.fi` state of one bound face; nothing is shared between shapers

Gate: `bash tools/shaping/run.sh`.
