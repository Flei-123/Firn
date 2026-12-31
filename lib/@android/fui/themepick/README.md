# lib/@android/fui/themepick

`themepick_file.fi` (also linked from `lib/@windows` and `lib/@web`): theme import and
export through the system's picker (in the browser the page's file chooser) over
`lib/services`, no permission needed. Called by `lib/fui/themepick` and the theme
editor. Tests: `tools/fui/themeweb.sh` (web import), `tools/fui/themeandroid.sh`.
