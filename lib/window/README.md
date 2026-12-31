# lib/window

The window back ends behind `window.window` (X11, Win32, Android) and what they share: `pointers.fi` (one record per
finger), `androidmotion.fi` (AMotionEvent, including Android's batched samples, into those records), clipboard, shell.

- Callers: `lib/plat` hosts, `lib/fui` app hosts.
- Tests: `tools/fui/pointers_main.fi`, `tools/android/pointers_check.sh`, `tools/android/swipe_check.sh`.
