# lib/font/varfont

OpenType variable fonts, written from the OpenType specification (no code of
another implementation). Freestanding: integer 16.16 arithmetic, no heap and no
global scratch, so raster threads may share a font.

| module | what it does |
|---|---|
| varmath | 16.16 helpers, the factor of one axis of a variation region |
| instance | the axes (`fvar`, `avar`), the coordinates of an instance, `HVAR`, `MVAR`, the GDEF store |
| itemstore | ItemVariationStore and DeltaSetIndexMap |
| tuples | `gvar` tuple headers, packed point numbers and deltas |
| gvar, infer | deltas applied to a glyph's points; inferred deltas of unnamed points |
| advance | the advance delta (`HVAR`, else phantom points) |
| deltas | `select_instance`: sets the coordinates and fills `Instance.deltas` |

Entry point: `font.ttf` (`font_var_set`).

Linking rule: code outside this folder reaches the delta code only through
`Instance.deltas`. A program that never calls `font_var_set` (every web fUi app)
then carries none of it after `FIRN_PRUNE_FIR`; a variable font draws its
default instance there. Nothing to install: calling `font_var_set` is what
links it. `tools/wasm/sizegate.sh` goes red when a direct call comes back. Callers needing the point deltas
themselves use `gvar`. Test: `tools/font/run.sh` (`tools/font/varfont.py`
compares with fontTools instances).

Not done: `cvar` (nothing here runs TrueType instructions), CFF2 instances (they
stay at the default), the left side bearing of an instance, the origin shift of
a moving left phantom point, and the box of `font_glyph_bbox` stays the default
instance's.
