# lib/mc/touch — on-screen controls and keyboard, platform neutral

`layout` (where the controls are, from picture size and dpi), `controls` (fingers to actions: game and panel mode),
`actions` (the queue). No client in here. Caller: `lib/mc/client/touch/`.

`softkeyboard` is the one on-screen keyboard for every text field (`softkb_request` from the field, `softkb_frame` from
each window loop: `cl_window`, `mc_menu_run`, `mc_startscreen_run`); `softtext` turns its edits into key strokes.

On a tablet (short side of 600 dp or more) the thumb controls sit higher than on a phone.

Tests: `tests/8160_mc_touch.fi`, `tests/8161_mc_softtext.fi`, `tests/8381_mc_touch_tablet.fi`.
