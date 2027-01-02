# item

Item stacks of the server.

- `stack.fi`: `Stack {item, count, damage, tag}`, the only representation of an item in slots, cursor, dropped items and containers.
- `tag_pool.fi`: interned extras behind `Stack.tag`; one pool at the root server instance.
- `charged.fi`: the arrows a loaded crossbow holds in its tag (`tools/mc/server/ranged_run.sh`).

Callers: `inv/`, `menu/`, `be/`, `ent/ent_item.fi`, the slot codecs `v763/sv_slot_v763.fi` and `v777/sv_slot_v777.fi`.

Gates: `tools/mc/server/inv_run.sh` (clicks against vanilla 1.20.1).
