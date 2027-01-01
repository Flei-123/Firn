# lib/mc/client/f3 — F3 combinations

Purpose: debug overlay toggle (on release) and the F3 combinations, including the game mode switcher. Entry point:
`feature.install`; `actions.fi` holds F3+C and F3+P, `debug_keys.fi` F3+A/B/G/H/I, `world_debug.fi` + `lines.fi` draw
hitboxes and chunk borders. Test: `tests/8242_mc_f3_location.fi`. Gates: `tools/mc/play/run_screen_f3.sh`, `run_f3_debug.sh`.
