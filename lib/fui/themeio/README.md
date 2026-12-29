# lib/fui/themeio

Theme files: one format, one reader, one writer. Format: [FORMAT.md](FORMAT.md).

| File | Task |
|---|---|
| `themetext.fi` | byte helpers (no str, no heap) |
| `themekeys.fi` | colour roles, lengths, ranges |
| `themedoc.fi` | a theme as a document (what an editor changes) |
| `themefill.fi` | typed setters (`str`, colour, number) |
| `themeparse.fi` | the reader, with all limits |
| `themewrite.fi` | the writer |
| `themeslots.fi` | word -> field of `theme.Theme` |
| `themecheck.fi` | contrast, ranking and fill rules; the readable correction |
| `themeresolve.fi` | document -> theme.Theme, checked |
| `themeramp.fi`, `themepreset.fi` | OrientOS scheme and preset conversion |
| `themestore.fi` | ids, the user's themes, the active theme |
| `themeback.fi`, `themeroot.fi` | WHERE the store is kept, the only per-platform part |
| `themefollow.fi` | live reload and preview on a running theme |
| `themeact.fi` | THE actions: list, load, preview, apply, revert, save as, export, import |

`themetext`, `themedoc`, `themekeys`, `themeparse` and `themewrite` also build in
the kernel profile (no `str`, no heap, no `fui.theme`), so OrientOS can use the
same reader; `check_theme_reader.sh` holds that.

| Platform | Store | Follows |
|---|---|---|
| Linux, Windows | `$FUI_THEME_DIR`, else `<config>/fui` (`%APPDATA%\fui`), shared by all programs | `plat.fuiwin` |
| Android | `<app files>/fui`, private to each app | `plat.fuiwin` |
| Web | `localStorage` (`fui.theme/...`), shared by the tabs of one origin | `lib/@web/fui/apphost.fi` |

Android apps cannot reach each other's folders without extra permissions, so a
theme travels there as a file the user picks (`act_import` / `act_export`).

Entry points: `fui.themefile` (apply a text), `themeact` (editor, settings page,
assistant), `plat.fuiwin` (windows follow the active theme).

Tests: `tools/fui/themeio_main.fi`, `themestore_main.fi` (needs `FUI_THEME_DIR`),
`themefile_main.fi`; live: `tools/fui/themeweb.sh` (Chromium), `themeandroid.sh`
(emulator), `themewine.sh` (Windows under Wine); gate against a second reader:
`tools/fui/check_theme_reader.sh`.
