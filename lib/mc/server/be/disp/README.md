# lib/mc/server/be/disp

What a dispenser does with one item. `../dispense.fi` picks the stack and the behaviour; `mouth.fi` (where it points, used up
stacks), `shots.fi` (projectiles and rockets), `vehicles.fi` (boats), `acts.fi` (buckets, bottle, flint and steel, bone meal, TNT, spawn eggs).

- Gate: `tools/mc/server/items_run.sh`, containers in `box_run.sh`.

Items without a behaviour here are thrown out.
