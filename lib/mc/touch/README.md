# lib/mc/touch — on-screen controls, platform neutral

`layout` (where the controls are, from picture size and dpi), `controls` (fingers to actions: game and panel mode),
`actions` (the queue). No window and no client in here. Caller: `lib/mc/client/touch/`.

Test: `tests/8160_mc_touch.fi`.
