# lib/@windows/fui

Windows-only parts of fUi, taken by the compiler for `--target=x86_64-windows`.

- `apphost.fi`, `appwinhost.fi`: window host of fui.app programs and screen programs.
- `screenbridge.fi`: connects a screen program's accessibility tree to UI Automation.
- `uiascrollcom.fi`, `uiatextcom.fi`: UIA ScrollPattern and TextPattern, installed by `lib/fui/uiacom.windows.fi`.
- `themepick.fi`: theme selection.

Gates: `tools/fui/uiacom.sh`, `tools/fui/uiatextcom.sh`, `tools/fui/appwin_wine.sh`.
