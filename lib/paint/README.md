# lib/paint

The CPU pixel layer: the canvas (premultiplied RGBA, clip stack, blend modes)
and what writes coverage onto it. Callers: lib/fui (painter, effect,
softshadow, fcache), lib/svg, lib/docview, lib/plat, lib/mc, lib/scene3d.

- `canvas.fi` — the canvas, rectangle fills and the write-back of a finished
  raster.
- `covruns.fi` — coverage kept as runs of ink cells (constant runs included).
- `runfill.fi` — write-back of such runs; same octets as
  `canvas_fill_raster`. Test: `tools/fui/covruns_main.fi`.
