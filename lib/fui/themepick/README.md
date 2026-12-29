# lib/fui/themepick

Choosing a theme: a list with pictures, the one in use marked, import of a theme file and back to
the standard look. Every change goes through `fui.themeio.themeact`.

| File | Task |
|---|---|
| `themepick_catalog.fi` | the list, apply, default, import (no window) |
| `themepick_picture.fi` | pixels of the small pictures (also the editor's swatches) |
| `themepick_problem.fi`, `themepick_text.fi` | why a file was refused, the words shown |
| `themepick_file.fi` | choosing the file; `lib/@android` (linked from `@windows`, `@web`) uses the system picker |
| `themepick_wake.fi` | fui.app: poll while a picker owes its answer |
| `themepick_app.fi` | view for a `fui.app` window (`themepick_show`) |
| `themepick_kit.fi` | view for a kit screen app (`fui.screen`), as in `examples/fui_apps/settings` |

The theme editor (`lib/fui/themeedit`) shows the same catalog as its gallery.

Tests: `tools/fui/themepick_main.fi` (no window), `tools/fui/themeweb.sh`, `tools/fui/themeandroid.sh`.
