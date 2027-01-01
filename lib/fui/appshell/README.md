# lib/fui/appshell

Notification, tray icon and start at login as plain app calls.

- Door: `lib/fui/appshell.fi`. The work is done by `std.toast`, `desktop.tray` and `desktop.autostart`.
- `appshell_note.fi` has an Android variant in `lib/@android/fui/appshell/`.
- Web: tray and autostart are the stubs in `lib/@web/desktop/` (always false).
- Gate: `tools/fui/appshell_gate.sh` (Linux under Xvfb + private D-Bus, Wine, web and Android compile).
