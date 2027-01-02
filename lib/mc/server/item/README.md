# item

Item stacks of the server.

- `stack.fi`: `Stack {item, count, damage, tag}`, the only representation of an item in slots, cursor, dropped items and containers.
- `tag_pool.fi`: interned extras behind `Stack.tag`; one pool at the root server instance.
- `item_record.fi`: the only way an item goes into an entity record (cargo, mob gear, stands, frames, projectiles, clouds);
  `tag_store.fi` keeps its extras in `firn_item_tags.bin`, because tag numbers do not survive a restart.
- `dye.fi`: the sixteen dye colors and their RGB values; `stew.fi`: the effect tag of a suspicious stew.
- `charged.fi`: the arrows a loaded crossbow holds in its tag (`tools/mc/server/ranged_run.sh`).
- `jar_names.fi`: English item names and item tags from the game jar; `nbt_match.fi`: partial NBT comparison (`/clear` predicates).
  Gate: `tools/mc/dedi/console_run.sh item_cmds.txt`.

Callers: `inv/`, `menu/`, `be/`, `ent/ent_item.fi`, the slot codecs `v763/sv_slot_v763.fi` and `v777/sv_slot_v777.fi`.

Gates: `tools/mc/server/inv_run.sh` (clicks against vanilla 1.20.1), `itemrec_run.sh` (items in entities across a restart).
