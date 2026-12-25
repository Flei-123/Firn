# lib/paint/canvas

The code behind `paint.canvas`. Import `paint.canvas` (lib/paint/canvas.fi), never these modules.

- `cnv_core.fi` the `Canvas` struct, life cycle, GPU hand-over, colour words
- `cnv_surface.fi` writes that bypass blending: clear, repaint, scroll, raw get/set
- `cnv_blend.fi` one blended pixel
- `cnv_clip.fi` the clip stack
- `cnv_rect.fi` anti-aliased rectangles
- `cnv_runs.fi` span and run kernels
- `cnv_raster.fi` write-back of a finished raster

One canvas for every consumer: a renderer with its own compositing arithmetic (Certus `paint.webcomp`)
builds on this struct instead of copying it.

Tests: tools/fui/canvas_repaint_main.fi, srcover_main.fi, covruns_main.fi, painter_canvas_main.fi.
