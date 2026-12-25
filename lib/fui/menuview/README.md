# lib/fui/menuview

The popup menu widget: picture, hit test and host glue for a `fui.ctxmenu` model.

## Entry point

`lib/fui/menuview.fi` (`import fui.menuview`) is the only public face. Code outside
this folder does not import the files here.

## Files

| File | Responsibility |
|------|----------------|
| `menuview_model.fi` | constants, view record, popup window hooks |
| `menuview_metrics.fi` | style rules, class names, sizes |
| `menuview_build.fi` | one scene per menu level |
| `menuview_levels.fi` | placing the levels (mirrored right to left), their windows and geometry |
| `menuview_scroll.fi` | which entries of a too-tall menu are in view |
| `menuview_paint.fi` | painting rows and levels |
| `menuview_input.fi` | hit test and the host glue |

## Tests

`tools/fui/menuview_main.fi`, `tools/fui/menuscroll_main.fi`, `tools/fui/ctxlive.py` (live X11).
