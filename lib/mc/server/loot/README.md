# loot

What a broken block drops, by the vanilla block loot tables.

- `tools/mc/server/gen_block_loot.py` turns the tables of a server jar into `lib/mc/vNNN/mc_loot_vNNN.fi` (regenerate, never edit):
  `python3 -I tools/mc/server/gen_block_loot.py <extracted jar> <version> <protocol> <out.fi>`.
- Text: `B <block>` starts a table, `P [?cond]` a pool, `I <item> [?cond] [=function]` a candidate; a pool gives its first matching one.
  A condition is `[!]atom[|atom]` with the atoms `silk`, `entity` (a player broke it), `tool=a,b`, `chance:N`, `fortune:N,N` (N per million), `property:value`.
  A function is `count:`, `add:`, `ore`, `uniform:`, `binom:`, `limit:`, optionally guarded by `@cond&cond`.
- `loot_book.fi` indexes the text per block, `loot_roll.fi` rolls it (`loot_cond.fi`, `loot_count.fi`, `loot_text.fi`).

Callers: `ent/ent_drop.fi`. Not modelled: explosion decay, shulker contents carried in the item, pot sherds.
