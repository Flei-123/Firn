# recipes/pack

Reads the data pack of the user's own game jar at start: recipes, item tags and recipe advancements. Nothing of Mojang
is stored in the repo. Entry: `load.load_book` (called by `sv_host`). Gate: `tools/mc/server/recipes_run.sh`.
