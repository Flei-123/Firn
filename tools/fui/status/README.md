# tools/fui/status

Source of the status symbol outlines (`lib/fui/ds_status_data.fi`).

- `symbols.mjs`, `devices.mjs`: the approved mockup symbols (SVG)
- `states.mjs`: every state that gets generated; `outline.py` flattens masks, strokes and clips
- Regenerate: `python3 gen.py <OsumSans-Semibold.ttf>` (needs node, fonttools, skia-pathops)
- Gate: `tools/fui/ds_symbol_main.fi`
