# lib/fui/themeedit

The theme editor as a fUi module. The program is
`examples/fui_apps/theme_editor`; a settings page can call
`themeedit.themeedit_build` for the same window.

It changes what programs look like only through `fui.themeio.themeact`.

| File | Task |
|---|---|
| `themeedit.fi` | entry: builds the window, wide/narrow arrangement |
| `themeedit_session.fi` | shared state, live preview, status line |
| `themeedit_draft.fi` | the theme being edited (no window) |
| `themeedit_contrast.fi` | one text pair: ratio and correction (no window) |
| `themeedit_problem.fi` | a refused theme as one translated sentence |
| `themeedit_text.fi` | every shown word (`uistr.t`) |
| `themeedit_picture.fi` | thumbnail, swatches and glass backdrop pixels |
| `themeedit_library.fi` | theme list |
| `themeedit_sample.fi` | live sample controls |
| `themeedit_adjust.fi`, `themeedit_colors.fi` | the settings |
| `themeedit_checks.fi` | contrast list with "Fix" |
| `themeedit_commands.fi`, `themeedit_files.fi` | actions, import and export |

Tests: `tools/fui/themeedit_main.fi` (model, needs `FUI_THEME_DIR`),
`tools/fui/themeedit_live.py` (real X server, next to a second program).

Limit: one editor per program (widget callbacks carry no user data).
