# lib/font

Font files to coverage: parsing, shaping tables and the glyph rasteriser. Used
by `fui.painter`, `svg.paint` and everything else that draws text.

Variable fonts cost size only where used: the delta code (`gvar`, `HVAR`, the
GDEF store, `rvrn`) is linked into a program that calls `font_var_set`, nothing
to install. Every other program (the web fUi apps among them) opens a variable
font at its default instance, with the same kerning and ligatures.

| module | what it does |
|---|---|
| ttf | the reader's public face: `Font`, opening, metrics, cmap, advances, kerning, variable instances, outlines |
| ttfglyf, ttfcontour, ttfoutline | `glyf` octets; one contour into the rasteriser; simple and composite glyphs with variation and synthetic bold (leaves below ttf) |
| ttfpos, ttfkern | `kern` table and GPOS pair/single with variation deltas; the kerning memo |
| ttfcff | `OTTO` outlines, including a `FontMatrix` that disagrees with `head` |
| cffslot, cffenable, cffauto | who links the CFF reader: native programs always, web programs only with `cff_enable` (else `font_init` refuses a CFF font). Gate: `tools/wasm/cffgate.sh` |
| gsubsets | the GSUB lookups a `Font` answers by itself: ligatures, `ccmp` sequences, `rvrn` of the instance |
| varfont/ | variable fonts (`fvar`, `avar`, `gvar`, `HVAR`, `MVAR`, GDEF variation store), see its README |
| sfnt/ | bounds checked readers and cmap formats 4 / 12, shared with Certus |
| faceinfo | face facts from OS/2 and head, through the readers of ttf only (Certus shares it) |
| embolden | synthetic bold: grows a decoded outline |
| outline_cells | the i32 cells of the outline scratch (ttf, embolden) |
| cff, cff2, cffcs, cff_data, gpath | CFF and CFF2 (default instance) tables, charstrings and paths; freestanding, because font.ttf is part of a kernel (checked by `tools/font/run.sh`) |
| cffglyphmap | `cff_init` / `cff_free`: charset, encoding and CID map on the hosted heap |
| gpathdump | text form of a glyph path for the fontTools cross-checks |
| type1, t1cs | Type 1 fonts and charstrings |
| raster | outlines to coverage |
| otlayout | what GSUB and GPOS share: script/language/feature selection, FeatureVariations, lookups, coverage, class tables (bounded reads over the file octets) |
| gsublookup | one GSUB lookup (single, multiple, ligature) over the read-only table; thread safe, used by `gsub` and by Certus |
| gsub, gpos | glyph substitution; pair and single kerning (`kern`, `dist`) |
| otsequence, otcontext | the glyph sequence and the contextual rule matcher shared by GSUB (5/6) and GPOS (7/8) |
| gposrun | distance adjustments of a shaped run, lookup by lookup incl. contextual ones; used by `fui.syllabic` |
| gposmark | mark attachment (GPOS mark-to-base/ligature/mark); used by `fui.runshape` |
| gpath | outlines as paths |
| metrics | font sets: advances, kerning, fallback ids |
| fallback, fontprov | fallback chain, font providers |
| colr, cbdt | colour glyphs |
| facemetrics | one face at one size: ascent, descent, line gap, x-height, advance, field width (font.metrics, Certus) |
| cssfonts | css-fonts-4 rules without a font file: family-name hash, weight ladder (Certus) |
| cssmatch/ | CSS font selection over a caller-owned face set, see its README (Certus) |
| emoji_data | GENERATED Unicode tables (tools/font/gen_emoji_data.py): emoji presentation, default ignorable |
| colorface | colour face questions of text layout: is it colour, bitmap advance (Certus) |
| platglyph, platmetrics | glyphs and metrics from the platform |

Tests: `tools/font/run.sh` (kernel build, CFF and variable fonts against
fontTools), `tools/fui/rasterhole_main.fi` (`raster_finish_hole` against the full
window, clean-up of the next one), `tools/docview/run_cff.sh` (CFF/CFF2 glyphs
against fontTools), `tools/docview/run_faceinfo.sh` (faceinfo and cmap
against fontTools), `tools/docview/run_colorface.sh` (every colour glyph
against fontTools), `tools/docview/run_layout.sh` (GSUB/GPOS against
HarfBuzz and on damaged fonts), `tools/fui/embolden_main.fi` (point geometry),
`tools/fui/synthbold_main.fi` (rendered synthetic bold), registered in
`tools/fui/run.sh`.
