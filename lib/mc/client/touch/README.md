# lib/mc/client/touch — touch controls in the running client

`feature` turns window pointers into key / mouse events (`cl_window.pump` calls `takes` and `pump`), `draw` paints the
controls. The logic is in `lib/mc/touch/` (test `tests/8160_mc_touch.fi`). On by default on a touch screen device
(`plat.touchdev`), `MCPLAY_TOUCH=0|1` overrides.

The on-screen keyboard is `mc.touch.softkeyboard`: a text field calls `softkb_request` while it draws itself focused.
