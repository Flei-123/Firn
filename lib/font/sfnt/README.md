# lib/font/sfnt

Reading the bytes of a font file, independent of any `Font` struct: `sfntread.fi` (bounds checked big endian
reads), `sfntcmap.fi` (cmap formats 4 and 12).

Callers: `lib/font/ttf.fi`, and Certus' own `font/ttf.fi`.

Tests: `tools/font/run.sh`.
