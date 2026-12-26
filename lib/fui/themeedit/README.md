# lib/fui/themeedit

The theme editor as a fUi module. The program is
`examples/fui_apps/theme_editor`; a settings page can call
`themeedit.themeedit_build` for the same window.

It changes what programs look like only through `fui.themeio.themeact`.

| File | Task |
|---|---|
| `themeedit.fi` | entry: builds the window, three columns or tabs |
| `themeedit.fss`, `themeedit_look.fi` | the whole look in theme roles, and the card/row helpers |
| `themeedit_session.fi` | shared state, live preview, revert, status line |
| `themeedit_draft.fi` | the theme being edited (no window) |
| `themeedit_contrast.fi` | one text pair: ratio and correction (no window) |
| `themeedit_problem.fi` | a refused theme as one translated sentence |
| `themeedit_text.fi` | every shown word (`uistr.t`) |
| `themeedit_picture.fi` | thumbnail, swatch and text-pair pixels |
| `themeedit_library.fi` | theme gallery (the whole card selects) |
| `themeedit_preview.fi` | a small program on a gradient, under the theme's glass |
| `themeedit_adjust.fi`, `themeedit_colors.fi` | the settings cards |
| `themeedit_checks.fi` | contrast verdict with one-click correction, list of all pairs |
| `themeedit_commands.fi`, `themeedit_files.fi` | actions, import and export |

Rules: nothing may move under the pointer when a message appears or a theme is
added; the editor is painted by the theme it edits, so it uses theme roles only.

Tests (the two window-less ones need an empty `FUI_THEME_DIR`):

- `tools/fui/themeedit_main.fi` -- model
- `tools/fui/themeeditui_main.fi` -- keyboard, screen reader names, revert, every theme
- `tools/fui/themeedit_live.py` -- real X server, next to a second program; finds the controls by name
  (`tools/fui/themeeditwhere_main.fi`)

Tools: `tools/fui/themeeditshot_main.fi` (review pictures),
`tools/fui/themeeditframe_main.fi` (frame time while a slider is dragged).

Limit: one editor per program (widget callbacks carry no user data).
