# lib/paint

The CPU pixel layer: the canvas (premultiplied RGBA, clip stack, blend modes)
and what writes coverage onto it. Callers: lib/fui (painter, effect,
shadowmap, covcache), lib/svg, lib/docview, lib/plat, lib/mc, lib/scene3d.

- `canvas.fi` — the canvas, rectangle fills and the write-back of a finished
  raster; public door of `canvas/`.
- `srcover.fi` — the integer src-over of a straight colour onto one pixel, for
  canvas fills and effects alike. Test: `tools/fui/srcover_main.fi`.
- `covruns.fi` — coverage kept as runs of ink cells (constant runs included).
- `runfill.fi` — write-back of such runs; same octets as
  `canvas_fill_raster`. Test: `tools/fui/covruns_main.fi`.
