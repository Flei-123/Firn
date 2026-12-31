# loot

What a broken block drops and what a generated chest holds, by the vanilla loot tables.

- `chest_table.fi` rolls a `loot_tables/chests/*.json` of the generator data directory with vanilla's draw order, `chest_fill.fi` spreads
  the result over the slots. Caller: `be/be_unpack.fi` (first access of a generated chest). Gate: `tools/mc/wgen/village_server_gate.sh`.
  Not modelled: the enchantment of `enchant_randomly` and the sound of `set_instrument` (the draws are made, the data is not attached).

- `tools/mc/server/gen_block_loot.py` turns the tables of a server jar into `lib/mc/vNNN/mc_loot_vNNN.fi` (regenerate, never edit):
  `python3 -I tools/mc/server/gen_block_loot.py <extracted jar> <version> <protocol> <out.fi>`.
- Text: `B <block>` starts a table, `P [?cond]` a pool, `I <item> [?cond] [=function]` a candidate; a pool gives its first matching one.
  A condition is `[!]atom[|atom]` with the atoms `silk`, `entity` (a player broke it), `tool=a,b`, `chance:N`, `fortune:N,N` (N per million), `property:value`.
  A function is `count:`, `add:`, `ore`, `uniform:`, `binom:`, `limit:`, optionally guarded by `@cond&cond`.
- `loot_book.fi` indexes the text per block, `loot_roll.fi` rolls it (`loot_cond.fi`, `loot_count.fi`, `loot_text.fi`).

Block drops: called by `ent/ent_drop.fi`. Not modelled: explosion decay, shulker contents carried in the item, pot sherds.
