# lib/mc/client/touch — touch controls in the running client

`feature` turns window pointers into key / mouse events (`cl_window.pump` calls `takes` and `pump`), `draw` paints the
controls. The logic is in `lib/mc/touch/` (test `tests/8160_mc_touch.fi`). On by default on a touch screen device
(`plat.touchdev`), `MCPLAY_TOUCH=0|1` overrides.

No on-screen keyboard yet: chat takes hardware / injected keys only (needs `window.text_input` with a text box).
