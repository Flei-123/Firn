# lib/fui/glass

The glass engine: what lies behind a rectangle, blurred and tinted, computed once and kept until the backdrop changes.

## Entry point

`lib/fui/glass.fi` is the only public face, and `lib/fui/glasspane.fi` is its only caller in the library. A surface that
wants glass (a box with `backdrop-filter`, a menu, a dialog) asks `glasspane`, never the engine: the pool, the partial
repaint and the "transparency is off" case live there. Gate: `tools/fui/check_glass.sh`.

## Files

| File | Responsibility |
|------|----------------|
| `glass_look.fi` | what a pane looks like: `Params`, the theme's presets, a plain blur, corner radii |
| `glass_paint.fi` | one pane from backdrop to canvas: prepare, blit |
| `glass_state.fi` | the kept state of one pane and its counters |
| `glass_backdrop.fi` | copy of the backdrop, finding what changed, shrinking and blurring only that |
| `glass_blur.fi` | box blur in three passes, exact Gaussian for the reference |
| `glass_shape.fi` | mask, tint overlay, displacement map |
| `glass_compose.fi` | finished pixels and the copy onto the canvas |
| `glass_area.fi` | pixel rectangles |
| `glass_mem.fi` | raw pixel access, buffers, four-lane arithmetic |

## Tests

`tools/fui/glass_main.fi` (engine), `tools/fui/glasspane_main.fi` (menu, dialog, title bar, tooltip),
`tools/fui/boxglass_main.fi` (any box, partial repaint equals a whole one), all through `tools/fui/run.sh`.
