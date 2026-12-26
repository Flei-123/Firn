# lib/fui/uiimage

Helpers of the picture blitter `lib/fui/uiimage.fi` (the public door).

- `uiimage_block.fi`: opaque pictures shrunk by a whole factor (1 included): integer block average (same octets as the
  box sampler), stored straight into the canvas row where the clip cannot change a pixel.

Callers: `uiimage.blend_rows`, `uiimage.sample_at`. Test: `tools/fui/imageblit_main.fi` (registered in `tools/fui/run.sh`).
