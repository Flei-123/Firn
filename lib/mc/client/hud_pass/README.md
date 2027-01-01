# lib/mc/client/hud_pass — the HUD of one picture

- `draw.fi`: the only list of what is drawn over the world. The CPU frame calls `draw_all`, GL and Vulkan call `record`.
- `cache.fi`: change marker. `Ctx.hud.ui` keeps the rectangles of the last HUD, `Ctx.hud.version` moves only when they differ;
  a back end uploads again only then. Without an open window the HUD is drawn at most every 16 ms.
- `MCPLAY_HUD_CACHE=0` draws and compares every picture (negative control of the gate).

Tests: `tests/8041_mc_hud_cache.fi`, gate `tools/mc/play/run_hud_cache.sh`.
