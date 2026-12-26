# Theme editor

Makes and changes fUi themes: gallery, live preview as a small program, settings
in cards, contrast check with correction, apply for every fUi program, import and
export.

```
theme_editor [--lang en|de|ar] [--theme light|dark] [--panel 1..4]
```

The window only; the editor is `lib/fui/themeedit`. Themes are stored as
described in `lib/fui/themeio/FORMAT.md` (`FUI_THEME_DIR` overrides the folder).

Test: `tools/fui/themeedit_live.py <theme_editor> <form> <themeeditwhere>`.
