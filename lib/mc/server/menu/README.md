# menu

Every window, the player's own inventory included, is a `menu.Menu`: an ordered list of slots with a rule each, plus the hooks of its
type (vanilla `AbstractContainerMenu`). A menu is rebuilt for every packet, so it never keeps a pointer between packets.

- `menu_state.fi`: the window kinds and what a session remembers. `registry.fi`: kind -> type; a new container adds itself there.
- `types/`: one file per family of windows (player, storage boxes, crafting table, furnaces, stonecutter, grindstone, smithing
  table, anvil, enchanting table, loom). `types/combiner.fi` is the shift-click rule of the windows laid out as inputs + result.
  A type may set `button` (window button packet) and `data` (window properties).
- `work_input.fi`: the button and rename packets.
- `clicks.fi`, `drag.fi`, `move.fi`, `ops.fi`, `rules.fi`: what a mouse action does. `craft.fi`: crafting grids, `special/` the recipes that read item tags.
- `input.fi` (client packets), `open.fi`, `use_block.fi`, `watch.fi` (per tick: still valid, resend, progress), `sync.fi`.
- `menu_wire.fi`: the packets of a protocol, filled by `v763/sv_menu_v763.fi` and `v777/sv_menu_v777.fi`.

Callers: `sv_dig.fi` (packets, right click on a block), `sv_core.fi` (tick phase).
Gates: `tools/mc/server/inv_run.sh` (window 0), `tools/mc/server/box_run.sh` (containers, `BOX_PROTOCOL=763|777`),
`tools/mc/server/stations_run.sh` (work windows against vanilla 1.20.1).

777 processes write no item NBT, so anvil and enchanting table hand out nothing there.
