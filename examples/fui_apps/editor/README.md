# editor

A text editor with fui.app: menus, find/replace, highlighting, recent files, several windows.
Entry: `main.fi` -> `editor_app.fi` (main window, timer) -> `editor_window.fi` (one window).
Opening, saving and the question about unsaved changes are `fui.appdoc` (on `fui.docfile`); the app calls no
file service itself.

Checks: `editor_check_main.fi` (model), `tools/fui/docflow_gate.sh` (no second file flow),
`tools/fui/editor_live.py` (real X11 windows), `tools/android/editor_close_check.sh`,
`tools/wasm/editorcheck.py`, golden `tools/fui/golden_editor/`.
