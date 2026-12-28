# lib/font/sfnt

Reading an SFNT font file, independent of any `Font` struct.

- `sfntface.fi`: `SfntFace` (table directory, head/hhea/maxp/hmtx, cmap choice and lookup). A `Font` embeds it.
- `sfntread.fi`: bounds checked big endian reads.
- `sfntcmap.fi`: cmap formats 4 and 12.
- `sfntkern.fi`: legacy `kern` pairs.

Callers: `lib/font/ttf.fi`, and Certus' own `font/ttf.fi`.

Tests: `tools/font/run.sh`.
