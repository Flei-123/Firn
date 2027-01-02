# mob/hive

Bees and their hives (vanilla 1.20.1 `BeehiveBlockEntity`, `Bee`).

- `hive.fi`: the bees inside, release, honey level. Ticked by `be/be_tick.fi`, emptied by `vitals/dig/block_break.fi` when mined.
- `hive_nbt.fi`: the saved `Bees` list (`be/record_nbt.fi`). `bee_goals.fi`: flower and way home (`species/bee.fi`).

Gate: `tools/mc/server/mob_group_run.sh bot_mobhive.cjs`. Not simulated: smoke, explosions and creative breaking keeping or freeing the bees, silk touch keeping the bees, nests generated
with bees, crops grown by pollinated bees.
