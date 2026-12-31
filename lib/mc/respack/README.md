# lib/mc/respack — resource packs chosen by the player or offered by the server

| File | Job |
|---|---|
| `rp_list.fi` | ordered list of pack names |
| `rp_store.fi` | `<game dir>/resourcepacks`, the saved selection `resourcepacks.txt` (top wins) |
| `rp_page.fi` | the "Select Resource Packs" screen (opened from the options) |
| `rp_download.fi` | worker thread: fetch a server pack, check its SHA-1, cache it in `server-resource-packs/` |

Server offer and the dialog: `client/cl_respack.fi`. The selection is loaded in `client/cl_gfx.gfx_packs_load`
(world textures, models, sounds; the menu textures stay vanilla).

Test: `tests/5951_mc_respack_list.fi`. Gate: `tools/mc/menu/run_respack.sh`.
