# lib/mc/recipebook — recipes declared by the server

Pure data, no window code. `rb_parse.parse_recipes` reads Update Recipes (1.20.1) into `rb_data.Recipes`;
`rb_select` answers what a station offers for one input, `rb_tags` reads one tag of Update Tags (loom patterns). Callers: `lib/mc/client/recipes`.
Test: `tests/7996_mc_recipes.fi`.
