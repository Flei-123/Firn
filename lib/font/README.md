# lib/font

Font files to coverage: parsing, shaping tables and the glyph rasteriser. Used
by `fui.painter`, `svg.paint` and everything else that draws text.

| module | what it does |
|---|---|
| ttf | TrueType tables, cmap, kerning, glyph outlines into the rasteriser |
| embolden | synthetic bold: grows a decoded outline |
| outline_cells | the i32 cells of the outline scratch (ttf, embolden) |
| cff, cffcs, cff_data | CFF outlines and charstrings |
| type1, t1cs | Type 1 fonts and charstrings |
| raster | outlines to coverage |
| gsub, gpath | glyph substitution, outlines as paths |
| metrics | font sets: advances, kerning, fallback ids |
| fallback, fontprov | fallback chain, font providers |
| colr, cbdt | colour glyphs |
| platglyph, platmetrics | glyphs and metrics from the platform |

Tests: `tools/fui/rasterhole_main.fi` (`raster_finish_hole` against the full
window, clean-up of the next one), `tools/fui/embolden_main.fi` (point geometry),
`tools/fui/synthbold_main.fi` (rendered synthetic bold), registered in
`tools/fui/run.sh`.
