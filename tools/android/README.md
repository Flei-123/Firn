# tools/android

Android builds (`build.sh`) and device gates on the x86_64 emulator.

- Shared helpers, sourced by the gates: `emulator.sh` (one emulator per machine, held by a lock), `dismiss_anr.sh`
  (system dialogs of a loaded emulator), `state.sh` (wait for a state instead of a time).
- `swipe_check.sh` with `swipe_app.fi` and `touchinject.fi`: finger scrolling and flings, and that only a tap (never a swipe) on a text field opens the on-screen keyboard. The swipe is written into the touch
  device; the app reports what arrived.
- `ctxmenu_check.sh` with `ctxmenu_input.sh`, `ctxmenu_app.fi` and `ctxmenu_probe.fi`: the context menu with real
  input. The app reports what arrived; lost or distorted inputs are repeated, wrong results are not.
- Callers: `tools/fui/run.sh`.
- `clipshare_check.sh`: copy and paste between two apps (the program of `tools/fui/clipshare/`).
- `repaintarea.sh`: the same areas on the emulator (measurement, no verdict).
