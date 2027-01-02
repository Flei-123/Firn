# lib/mc/font

The one way text is drawn: code point -> glyph from the font definitions of the user's pack (vanilla's providers: space,
bitmap sheets of the jar, unihex from Mojang's asset objects). No other module keeps glyph tables or widths.

- `utf8.fi`: UTF-8 to code points; drawn runs are u32 code points.
- `load.fi` (`font_load`, called by `mc_gui_pack.gpack_open`), `bitmap.fi`, `unihex.fi`: the providers.
- "Force Unicode Font" (`load.font_set_uniform`) reloads the store from `minecraft:uniform`; `store.generation` drops painted caches.
- `store.fi`: glyphs and metrics (advances in half pixels), missing box, same-width swap for obfuscated text.
- `measure.fi`: widths and line breaks.
- `paint.fi`: 2D text on the HUD raster (chat, menus, windows, tab list).
- `page.fi`: glyph page in the quad sprite sheet for text in the world (`quad/world_text.fi`, name tags).

Without a pack the built-in 5x7 font of `mc_hud` is drawn through the same functions.

Not built: fonts of resource packs, the `font` style of components (alt, uniform), right-to-left shaping.

Tests: `tests/8420_mc_font_glyphs.fi`; gate `tools/mc/play/run_unicode_text.sh [uniform]` (against the real client).
