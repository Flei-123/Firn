# lib/mc/client/recipes — windows that show the server's recipes

Entry: `feature.install` (from `cl_features`). `stonecutter` / `loom` register their buttons in `cl_panel`; `book*` is the recipe book of the
inventory, crafting table and furnaces (called by the two panel views). Pure logic: `lib/mc/recipebook`.
Gates: `tools/mc/play/run_screen_stations.sh`, `run_screen_recipes.sh`; tests `tests/799{0,1}_*.fi`.
