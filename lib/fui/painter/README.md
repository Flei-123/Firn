# lib/fui/painter

The drawing layer of fUi: every control paints through it. Import `fui.painter`
(lib/fui/painter.fi, the public door), never these modules directly, so the
pinned toolchains of Certus and OrientOS keep seeing one API.

| module | what it does |
|---|---|
| painter_core | `Painter` struct, life cycle, canvas, font, backend |
| painter_faces | font slots, fallback chain, weight faces |
| painter_helpers | clamping, UTF-8, `mit_alpha`, pixel spans |
| painter_path | round-rectangle and ring outlines into the rasteriser (also used by Certus) |
| painter_window | raster window, clip cut, corner band |
| painter_shapes | rectangles, lines, rounded boxes, rings |
| painter_gradient | linear gradients, written in stretches of one colour (gate `gradrun`) |
| painter_bg_cache | cache of painted page grounds |
| painter_radial | soft radial lights (CPU and GPU) |
| painter_run | `TextRun` and its setters |
| painter_advance | advance, kerning, width, fitting |
| painter_wrap | ellipsis and word wrapping |
| painter_glyph | glyphs into the raster, weight, slant, outline |
| painter_draw | the shadow, outline and glyph passes of a run |
| painter_color_glyphs | CBDT emoji and COLR fonts |
| painter_lcd_text | LCD subpixel text, run dispatch |
| painter_gpu_text | runs on the GPU atlas |
| painter_kept | runs from the glyph and line caches |
| painter_text | plain text calls, baseline, caret bar |
| painter_bidi_store | bidi work area and accessors |
| painter_bidi_prepare | whether a text needs shaping; levels, spacing |
| painter_bidi_shape | runs of one level, face and script to glyphs and clusters |
| painter_bidi_layout | measuring, wrapping and painting bidi lines |
| painter_bidi_caret | caret, hit test, selection |
| painter_field | measuring for the text field, password mask |

Tests and gates: tools/fui/{text,bidi,gallery*,preview,softshadow,roundcache}_main.fi,
`sh tools/fui/gallery_golden.sh`, `sh tools/fui/showcase.sh`, and the callgrind
count of `examples/codehub --bench` (this is hot code: keep the frame cost).
